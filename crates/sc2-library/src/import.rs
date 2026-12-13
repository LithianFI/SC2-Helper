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
    let mut opponents = replay
        .players
        .iter()
        .filter(|player| player.team != me.team)
        .peekable();
    if opponents.peek().is_none() {
        GameKind::NoOpponent
    } else if opponents.any(|player| !player.is_human) {
        GameKind::VersusAi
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

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::{GameLoop, GameResult, Player, Race};

    const ME: ToonHandle = ToonHandle {
        region: 2,
        realm: 1,
        id: 1,
    };

    fn player(player_id: u8, team: u8, is_human: bool) -> Player {
        Player {
            player_id,
            user_id: None,
            name: format!("p{player_id}"),
            clan_tag: None,
            race: Race::Protoss,
            result: GameResult::Undecided,
            team,
            toon: ToonHandle {
                region: 2,
                realm: 1,
                id: u64::from(player_id),
            },
            is_human,
        }
    }

    fn replay(players: Vec<Player>) -> Replay {
        Replay {
            map: "Test".into(),
            ended_at_unix: 0,
            game_build: 0,
            duration: GameLoop(0),
            players,
            builds: vec![],
            stats: vec![],
            units: vec![],
            commands: vec![],
        }
    }

    #[test]
    fn kinds_from_who_took_part() {
        let me = || player(1, 0, true);
        assert_eq!(
            classify(&replay(vec![me(), player(2, 1, true)]), ME),
            GameKind::Played
        );
        assert_eq!(
            classify(&replay(vec![me(), player(2, 1, false)]), ME),
            GameKind::VersusAi
        );
        assert_eq!(
            classify(&replay(vec![me(), player(2, 0, true)]), ME),
            GameKind::NoOpponent
        );
        assert_eq!(
            classify(&replay(vec![player(2, 0, true), player(3, 1, true)]), ME),
            GameKind::Observed
        );
        // An AI ally against humans is still a real game.
        let with_ai_ally = replay(vec![
            me(),
            player(2, 0, false),
            player(3, 1, true),
            player(4, 1, true),
        ]);
        assert_eq!(classify(&with_ai_ally, ME), GameKind::Played);
    }
}
