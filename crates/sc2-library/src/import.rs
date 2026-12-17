//! Parse → analyse → store, for single files and whole folders.

use crate::discovery::ReplayFolder;
use sc2_analysis::{ANALYSIS_VERSION, AnalysisSettings, PlayerAnalysis, analyse_player};
use sc2_model::{Replay, ToonHandle};
use sc2_store::{FileStamp, GameKind, GameSource, NewGame, Store, StoreResult};
use std::path::{Path, PathBuf};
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

/// A folder the library imports from, read with its subfolders: players sort their own
/// replays into folders, and pro packs are usually sorted by event and round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryFolder {
    pub path: PathBuf,
    pub source: GameSource,
}

impl LibraryFolder {
    pub fn reference(path: PathBuf) -> Self {
        Self {
            path,
            source: GameSource::Reference,
        }
    }

    /// Listed up front, so an import can report its progress.
    pub fn replay_files(&self) -> Vec<PathBuf> {
        replay_files(&self.path)
    }
}

impl From<&ReplayFolder> for LibraryFolder {
    fn from(folder: &ReplayFolder) -> Self {
        Self {
            path: folder.path.clone(),
            source: GameSource::Own(folder.toon),
        }
    }
}

pub fn is_replay_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(REPLAY_EXTENSION))
}

/// Imports the files, calling `on_outcome` after each. Store errors abort; bad replays are
/// recorded and skipped.
pub fn import_files(
    store: &mut Store,
    files: &[PathBuf],
    source: GameSource,
    settings: &AnalysisSettings,
    mut on_outcome: impl FnMut(&ImportOutcome),
) -> StoreResult<()> {
    for path in files {
        on_outcome(&import_file(store, path, source, settings)?);
    }
    Ok(())
}

/// Replay files in the folder and its subfolders. Unreadable folders are skipped;
/// symlinked folders are not followed, so links cannot loop.
fn replay_files(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![folder.to_owned()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if is_folder {
                pending.push(path);
            } else if is_replay_file(&path) {
                files.push(path);
            }
        }
    }
    files
}

pub fn import_file(
    store: &mut Store,
    path: &Path,
    source: GameSource,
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
    // A crash on one odd replay must not stop the import; it is recorded like a bad file.
    let read = std::panic::catch_unwind(|| read_game(path, source, settings))
        .unwrap_or_else(|panic| Err(format!("crashed while reading: {}", panic_text(&*panic))));
    let ReadGame {
        replay,
        kind,
        analyses,
    } = match read {
        Ok(game) => game,
        Err(message) => {
            store.save_failure(&stamp, &message, ANALYSIS_VERSION)?;
            return Ok(ImportOutcome::Failed(message));
        }
    };
    store.save_game(
        &NewGame {
            file: &stamp,
            source,
            kind,
            replay: &replay,
            analyses: &analyses,
        },
        ANALYSIS_VERSION,
    )?;
    Ok(ImportOutcome::Imported(kind))
}

struct ReadGame {
    replay: Replay,
    kind: GameKind,
    analyses: Vec<PlayerAnalysis>,
}

/// Parses and analyses a replay; the error is the message to record for the file.
fn read_game(
    path: &Path,
    source: GameSource,
    settings: &AnalysisSettings,
) -> Result<ReadGame, String> {
    let replay = sc2_parse::parse_replay(path).map_err(|error| error.to_string())?;
    let kind = match source {
        GameSource::Own(owner) => classify(&replay, owner),
        GameSource::Reference => GameKind::Observed,
    };
    let analyses = replay
        .players
        .iter()
        .filter_map(|player| analyse_player(&replay, player.player_id, settings))
        .collect();
    Ok(ReadGame {
        replay,
        kind,
        analyses,
    })
}

/// The message a panic was raised with, when it is text.
fn panic_text(panic: &(dyn std::any::Any + Send)) -> &str {
    panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("unknown error")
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
            mmr: None,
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
            actions: vec![],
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

    #[test]
    fn subfolders_are_read() {
        let root = std::env::temp_dir().join(format!("sc2-library-walk-{}", std::process::id()));
        let nested = root.join("Event").join("Round 1");
        std::fs::create_dir_all(&nested).unwrap();
        for path in [
            root.join("top.SC2Replay"),
            nested.join("deep.sc2replay"),
            nested.join("notes.txt"),
        ] {
            std::fs::write(path, b"").unwrap();
        }
        let mut names: Vec<String> = replay_files(&root)
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(names, vec!["deep.sc2replay", "top.SC2Replay"]);
    }
}
