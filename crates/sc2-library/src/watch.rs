//! Watches replay folders and reports replay files once the game has finished writing them.

use crate::import::{LibraryFolder, is_replay_file};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use sc2_store::GameSource;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// A file counts as finished once its size has not changed for this long.
const SETTLE_TIME: Duration = Duration::from_secs(1);
const POLL_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReplay {
    pub path: PathBuf,
    pub source: GameSource,
}

/// Stops watching when dropped; `on_replay` is then no longer called.
pub struct ReplayWatcher {
    _watcher: RecommendedWatcher,
}

impl ReplayWatcher {
    /// Calls `on_replay`, on a thread of its own, for each replay that appears in the folders.
    pub fn start(
        folders: &[LibraryFolder],
        on_replay: impl FnMut(NewReplay) + Send + 'static,
    ) -> notify::Result<Self> {
        let (raw_sender, raw_receiver) = mpsc::channel::<PathBuf>();
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            let Ok(event) = event else {
                return;
            };
            if event.kind.is_create() || event.kind.is_modify() {
                for path in event.paths.into_iter().filter(|path| is_replay_file(path)) {
                    let _ = raw_sender.send(path);
                }
            }
        })?;
        for folder in folders {
            let mode = if folder.includes_subfolders() {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            };
            watcher.watch(&folder.path, mode)?;
        }

        let folders = folders.to_vec();
        thread::spawn(move || settle_loop(&raw_receiver, &folders, on_replay));
        Ok(Self { _watcher: watcher })
    }
}

/// The source of the watched folder holding the file; the innermost one if folders nest.
fn source_of(path: &Path, folders: &[LibraryFolder]) -> Option<GameSource> {
    let parent = path.parent()?;
    folders
        .iter()
        .filter(|folder| {
            parent == folder.path
                || (folder.includes_subfolders() && parent.starts_with(&folder.path))
        })
        .max_by_key(|folder| folder.path.components().count())
        .map(|folder| folder.source)
}

struct Pending {
    size: Option<u64>,
    since: Instant,
}

/// Collects changed paths and emits each once its size has been stable for `SETTLE_TIME`.
fn settle_loop(
    raw: &Receiver<PathBuf>,
    folders: &[LibraryFolder],
    mut on_replay: impl FnMut(NewReplay),
) {
    let mut pending: HashMap<PathBuf, Pending> = HashMap::new();
    loop {
        match raw.recv_timeout(POLL_INTERVAL) {
            Ok(path) => {
                pending.entry(path).or_insert(Pending {
                    size: None,
                    since: Instant::now(),
                });
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        for path in take_settled(&mut pending) {
            if let Some(source) = source_of(&path, folders) {
                on_replay(NewReplay { path, source });
            }
        }
    }
}

fn take_settled(pending: &mut HashMap<PathBuf, Pending>) -> Vec<PathBuf> {
    let now = Instant::now();
    let mut settled = Vec::new();
    pending.retain(|path, state| {
        let size = std::fs::metadata(path).ok().map(|metadata| metadata.len());
        if size.is_none() {
            return false; // deleted or renamed away
        }
        if size != state.size {
            *state = Pending { size, since: now };
            return true;
        }
        if now.duration_since(state.since) < SETTLE_TIME {
            return true;
        }
        settled.push(path.clone());
        false
    });
    settled
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::ToonHandle;

    const OWNER: ToonHandle = ToonHandle {
        region: 2,
        realm: 1,
        id: 1,
    };

    #[test]
    fn source_comes_from_the_folder_holding_the_file() {
        let own = LibraryFolder {
            path: PathBuf::from("/replays/mine"),
            source: GameSource::Own(OWNER),
        };
        let pro = LibraryFolder::reference(PathBuf::from("/replays/pro"));
        let folders = [own, pro];
        let source = |path: &str| source_of(Path::new(path), &folders);
        assert_eq!(
            source("/replays/mine/a.SC2Replay"),
            Some(GameSource::Own(OWNER))
        );
        assert_eq!(
            source("/replays/mine/sub/a.SC2Replay"),
            None,
            "own folders are flat"
        );
        assert_eq!(
            source("/replays/pro/Event/R1/a.SC2Replay"),
            Some(GameSource::Reference)
        );
        assert_eq!(source("/replays/elsewhere/a.SC2Replay"), None);
    }
}
