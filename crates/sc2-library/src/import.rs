//! Parse → analyse → store, for single files and whole folders.

use crate::discovery::ReplayFolder;
use sc2_analysis::{ANALYSIS_VERSION, AnalysisSettings, PlayerAnalysis, analyse_player};
use sc2_model::{Replay, ToonHandle};
use sc2_store::{FileStamp, GameKind, GameSource, NewGame, Store, StoreResult};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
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

/// Imports the files, calling `on_outcome` after each, in the order they finish. Store errors
/// abort; bad replays are recorded and skipped.
///
/// Reading and analysing (~17 ms of CPU per replay) runs on several threads; saving stays on
/// this one, the only user of `store`, as SQLite takes one writer at a time and saving is cheap.
pub fn import_files(
    store: &mut Store,
    files: &[PathBuf],
    source: GameSource,
    settings: &AnalysisSettings,
    mut on_outcome: impl FnMut(&ImportOutcome),
) -> StoreResult<()> {
    let mut pending = Vec::new();
    for path in files {
        match check_file(store, path)? {
            FileCheck::Needed(stamp) => pending.push(stamp),
            FileCheck::Done(outcome) => on_outcome(&outcome),
        }
    }
    let readers = reader_count(pending.len());
    let next = AtomicUsize::new(0);
    let (sender, read_games) = mpsc::sync_channel(readers * QUEUED_PER_READER);
    std::thread::scope(|scope| {
        for _ in 0..readers {
            let sender = sender.clone();
            let (next, pending) = (&next, &pending);
            scope.spawn(move || {
                while let Some(stamp) = pending.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let read = read_game_safely(&stamp.path, source, settings);
                    // The receiver is gone only when saving failed; nothing more is wanted.
                    if sender.send((stamp, read)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        // Returning early drops the receiver, which stops the readers before the scope joins them.
        for (stamp, read) in read_games {
            on_outcome(&save(store, stamp, source, read)?);
        }
        Ok(())
    })
}

/// Threads left for the game and the UI while a large import reads replays.
const RESERVED_THREADS: usize = 2;
/// Read games waiting to be saved, per reader; bounds memory if saving falls behind.
const QUEUED_PER_READER: usize = 2;

pub(crate) fn reader_count(files: usize) -> usize {
    let available = std::thread::available_parallelism().map_or(1, usize::from);
    available
        .saturating_sub(RESERVED_THREADS)
        .clamp(1, files.max(1))
}

/// Replay files in the folder and its subfolders. Unreadable folders are skipped;
/// symlinked folders are not followed, so links cannot loop.
pub fn replay_files(folder: &Path) -> Vec<PathBuf> {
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
    match check_file(store, path)? {
        FileCheck::Needed(stamp) => {
            let read = read_game_safely(path, source, settings);
            save(store, &stamp, source, read)
        }
        FileCheck::Done(outcome) => Ok(outcome),
    }
}

enum FileCheck {
    Needed(FileStamp),
    /// Nothing to read: unchanged since its import, or gone.
    Done(ImportOutcome),
}

fn check_file(store: &Store, path: &Path) -> StoreResult<FileCheck> {
    let stamp = match file_stamp(path) {
        Ok(stamp) => stamp,
        // Vanished or unreadable; nothing to record against.
        Err(error) => return Ok(FileCheck::Done(ImportOutcome::Failed(error.to_string()))),
    };
    Ok(if store.needs_import(&stamp, ANALYSIS_VERSION)? {
        FileCheck::Needed(stamp)
    } else {
        FileCheck::Done(ImportOutcome::Unchanged)
    })
}

/// A crash on one odd replay must not stop the import; it is recorded like a bad file.
fn read_game_safely(
    path: &Path,
    source: GameSource,
    settings: &AnalysisSettings,
) -> Result<ReadGame, String> {
    std::panic::catch_unwind(|| read_game(path, source, settings))
        .unwrap_or_else(|panic| Err(format!("crashed while reading: {}", panic_text(&*panic))))
}

fn save(
    store: &mut Store,
    stamp: &FileStamp,
    source: GameSource,
    read: Result<ReadGame, String>,
) -> StoreResult<ImportOutcome> {
    let ReadGame {
        replay,
        kind,
        analyses,
    } = match read {
        Ok(game) => game,
        Err(message) => {
            store.save_failure(stamp, &message, ANALYSIS_VERSION)?;
            return Ok(ImportOutcome::Failed(message));
        }
    };
    store.save_game(
        &NewGame {
            file: stamp,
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
            map_record: Default::default(),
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

    #[test]
    fn parallel_import_records_every_file_once() {
        let root =
            std::env::temp_dir().join(format!("sc2-library-parallel-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        // Not replays: each is read on a reader thread and recorded as a failure.
        let files: Vec<PathBuf> = (0..20)
            .map(|index| {
                let path = root.join(format!("game{index}.SC2Replay"));
                std::fs::write(&path, b"not a replay").unwrap();
                path
            })
            .collect();
        let mut store = Store::open_in_memory().unwrap();
        let settings = AnalysisSettings::default();
        let import = |store: &mut Store| {
            let mut outcomes = Vec::new();
            import_files(store, &files, GameSource::Reference, &settings, |outcome| {
                outcomes.push(outcome.clone());
            })
            .unwrap();
            outcomes
        };

        let first = import(&mut store);
        let second = import(&mut store);
        std::fs::remove_dir_all(&root).unwrap();

        assert_eq!(first.len(), files.len());
        assert!(
            first
                .iter()
                .all(|outcome| matches!(outcome, ImportOutcome::Failed(_)))
        );
        assert_eq!(
            second,
            vec![ImportOutcome::Unchanged; files.len()],
            "failures are remembered"
        );
    }
}
