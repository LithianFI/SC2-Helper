//! Parse → analyse → store, for single files and whole folders.

use crate::discovery::ReplayFolder;
use sc2_analysis::{ANALYSIS_VERSION, AnalysisSettings, PlayerAnalysis, analyse_player};
use sc2_model::{Replay, ToonHandle};
use sc2_store::{FileStamp, GameKind, NewGame, Store, StoreResult};
use std::path::Path;
use std::time::UNIX_EPOCH;

const REPLAY_EXTENSION: &str = "SC2Replay";

#[derive(Debug, Clone, PartialEq)]
pub enum ImportOutcome {
    Imported(GameKind),
    /// Already imported and unchanged.
    Unchanged,
    /// Could not be read as a replay; recorded so it is not retried until it changes.
    Failed(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportSummary {
    pub imported: u32,
    pub unchanged: u32,
    pub failed: u32,
}

pub fn is_replay_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(REPLAY_EXTENSION))
}

/// Imports every replay in the folder. Store errors abort; bad replays are recorded and skipped.
pub fn import_folder(
    store: &mut Store,
    folder: &ReplayFolder,
    settings: &AnalysisSettings,
) -> StoreResult<ImportSummary> {
    let mut summary = ImportSummary::default();
    let Ok(entries) = std::fs::read_dir(&folder.path) else {
        return Ok(summary);
    };
    for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
        if !is_replay_file(&path) {
            continue;
        }
        match import_file(store, &path, folder.toon, settings)? {
            ImportOutcome::Imported(_) => summary.imported += 1,
            ImportOutcome::Unchanged => summary.unchanged += 1,
            ImportOutcome::Failed(_) => summary.failed += 1,
        }
    }
    Ok(summary)
}

pub fn import_file(
    store: &mut Store,
    path: &Path,
    owner: ToonHandle,
    settings: &AnalysisSettings,
) -> StoreResult<ImportOutcome> {
    let stamp = match file_stamp(path) {
        Ok(stamp) => stamp,
        // Vanished or unreadable; nothing to record against.
        Err(error) => return Ok(ImportOutcome::Failed(error.to_string())),
    };
    if !store.needs_import(&stamp, ANALYSIS_VERSION)? {
        return Ok(ImportOutcome::Unchanged);
    }
    let replay = match sc2_parse::parse_replay(path) {
        Ok(replay) => replay,
        Err(error) => {
            let message = error.to_string();
            store.save_failure(&stamp, &message, ANALYSIS_VERSION)?;
            return Ok(ImportOutcome::Failed(message));
        }
    };
    let kind = classify(&replay, owner);
    let analyses: Vec<PlayerAnalysis> = replay
        .players
        .iter()
        .filter_map(|player| analyse_player(&replay, player.player_id, settings))
        .collect();
    store.save_game(
        &NewGame {
            file: &stamp,
            owner,
            kind,
            replay: &replay,
            analyses: &analyses,
        },
        ANALYSIS_VERSION,
    )?;
    Ok(ImportOutcome::Imported(kind))
}

pub fn classify(replay: &Replay, owner: ToonHandle) -> GameKind {
    let Some(me) = replay.player_by_toon(owner) else {
        return GameKind::Observed;
    };
    if replay.players.iter().all(|player| player.team == me.team) {
        GameKind::NoOpponent
    } else {
        GameKind::Played
    }
}

fn file_stamp(path: &Path) -> std::io::Result<FileStamp> {
    let metadata = std::fs::metadata(path)?;
    let modified = metadata.modified()?;
    let modified_unix = modified
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    Ok(FileStamp {
        path: path.to_owned(),
        size: metadata.len(),
        modified_unix,
    })
}
