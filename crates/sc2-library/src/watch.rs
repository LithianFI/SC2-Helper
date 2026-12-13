//! Watches replay folders and reports replay files once the game has finished writing them.

use crate::discovery::ReplayFolder;
use crate::import::is_replay_file;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use sc2_model::ToonHandle;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// A file counts as finished once its size has not changed for this long.
const SETTLE_TIME: Duration = Duration::from_secs(1);
const POLL_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReplay {
    pub path: PathBuf,
    pub owner: ToonHandle,
}

/// Stops watching when dropped; the receiver then disconnects.
pub struct ReplayWatcher {
    _watcher: RecommendedWatcher,
}

impl ReplayWatcher {
    pub fn start(folders: &[ReplayFolder]) -> notify::Result<(Self, Receiver<NewReplay>)> {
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
            watcher.watch(&folder.path, RecursiveMode::NonRecursive)?;
        }

        let (sender, receiver) = mpsc::channel();
        let owners: HashMap<PathBuf, ToonHandle> = folders
            .iter()
            .map(|folder| (folder.path.clone(), folder.toon))
            .collect();
        thread::spawn(move || settle_loop(&raw_receiver, &sender, &owners));
        Ok((Self { _watcher: watcher }, receiver))
    }
}

struct Pending {
    size: Option<u64>,
    since: Instant,
}

/// Collects changed paths and emits each once its size has been stable for `SETTLE_TIME`.
fn settle_loop(
    raw: &Receiver<PathBuf>,
    sender: &Sender<NewReplay>,
    owners: &HashMap<PathBuf, ToonHandle>,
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
            let owner = path.parent().and_then(|folder| owners.get(folder));
            if let Some(&owner) = owner
                && sender.send(NewReplay { path, owner }).is_err()
            {
                return;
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
