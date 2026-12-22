//! Keeps the replay library current: imports all folders at startup, then imports new
//! replays as the watcher reports them, and follows changes to the own and reference folders.
//! Runs on its own thread with its own database connection, and tells the UI through
//! the `library-changed` event.

use crate::accounts::SharedFolders;
use crate::locks::lock_recovering;
use sc2_analysis::AnalysisSettings;
use sc2_library::{
    ImportOutcome, LibraryFolder, NewReplay, ReplayFolder, ReplayWatcher, import_file, import_files,
};
use sc2_store::Store;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const LIBRARY_CHANGED_EVENT: &str = "library-changed";
const DATABASE_FILE: &str = "library.sqlite";
/// How often an import tells the UI of its progress.
const PROGRESS_INTERVAL: Duration = Duration::from_secs(2);
/// How often a running import has the UI reload its game lists. A reload recomputes every game,
/// which takes the UI a noticeable moment on a large library, so it is rarer than progress.
const GAMES_RELOAD_INTERVAL: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderInfo {
    pub toon: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStatus {
    /// The included profiles' replay folders.
    pub folders: Vec<FolderInfo>,
    /// Folders of reference games, such as pro replay packs.
    pub reference_folders: Vec<String>,
    pub is_importing: bool,
    pub is_watching: bool,
    /// Files the running import has gone through, out of `import_total`.
    pub import_done: u32,
    pub import_total: u32,
    pub imported: u32,
    pub failed: u32,
    pub last_error: Option<String>,
    /// Goes up when stored games changed in a way the UI should reload its lists for.
    pub games_version: u64,
    /// The win model is being recalibrated: files read of `training_total`.
    pub is_training: bool,
    pub training_done: u32,
    pub training_total: u32,
    /// Why the last recalibration kept the model it had.
    pub training_error: Option<String>,
}

/// What the worker acts on, in arrival order.
pub enum WorkerEvent {
    Replay(NewReplay),
    /// The full new list; the worker imports added folders and forgets removed ones.
    ReferenceFoldersChanged(Vec<PathBuf>),
    /// The included profiles' folders, after an account or StarCraft II folder setting changed.
    OwnFoldersChanged(Vec<ReplayFolder>),
}

/// Shared with commands; the store here is the UI's read connection.
pub struct Library {
    pub store: Mutex<Store>,
    pub status: Arc<Mutex<LibraryStatus>>,
    /// The included profiles' replay folders.
    pub folders: SharedFolders,
    /// Every profile found, included or not, so reference folders cannot overlap any of them.
    pub found: Mutex<Vec<ReplayFolder>>,
    /// The system's Documents folder, searched for the game's folder.
    pub documents_dir: Option<PathBuf>,
    pub worker: Sender<WorkerEvent>,
}

impl Library {
    /// The store, for a command. A poisoned lock is an error rather than recovered: the panic may
    /// have left a write half done.
    pub fn store(&self) -> Result<MutexGuard<'_, Store>, String> {
        self.store.lock().map_err(|error| error.to_string())
    }

    /// Applies a change to the shared status and tells the UI, for work outside the import
    /// worker; returns what `change` returns.
    pub fn change_status<T>(
        &self,
        app: &AppHandle,
        change: impl FnOnce(&mut LibraryStatus) -> T,
    ) -> T {
        let (result, snapshot) = {
            let mut status = lock_recovering(&self.status);
            let result = change(&mut status);
            (result, status.clone())
        };
        if let Err(error) = app.emit(LIBRARY_CHANGED_EVENT, snapshot) {
            eprintln!("failed to notify the UI: {error}");
        }
        result
    }
}

pub fn start(
    app: &AppHandle,
    data_dir: &Path,
    documents_dir: Option<PathBuf>,
) -> Result<Library, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(data_dir)?;
    let database = database_path(data_dir);
    let store = Store::open(&database)?;
    let found = crate::accounts::find(&store, documents_dir.as_deref())?;
    let folders = crate::accounts::included(&store, &found)?;
    let reference_folders = crate::reference::saved_folders(&store)?;
    let status = Arc::new(Mutex::new(LibraryStatus {
        folders: folders.iter().map(folder_info).collect(),
        reference_folders: path_texts(&reference_folders),
        is_importing: true,
        ..LibraryStatus::default()
    }));

    let (sender, events) = mpsc::channel();
    let worker = Worker {
        app: app.clone(),
        status: Arc::clone(&status),
        database,
        own_folders: folders.clone(),
        reference_folders,
        events: sender.clone(),
    };
    std::thread::spawn(move || worker.run(&events));
    Ok(Library {
        store: Mutex::new(store),
        status,
        folders: Arc::new(Mutex::new(folders)),
        found: Mutex::new(found.profiles),
        documents_dir,
        worker: sender,
    })
}

pub fn database_path(data_dir: &Path) -> PathBuf {
    data_dir.join(DATABASE_FILE)
}

fn folder_info(folder: &ReplayFolder) -> FolderInfo {
    FolderInfo {
        toon: folder.toon.to_string(),
        path: folder.path.to_string_lossy().into_owned(),
    }
}

fn path_texts(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

struct Worker {
    app: AppHandle,
    status: Arc<Mutex<LibraryStatus>>,
    database: PathBuf,
    own_folders: Vec<ReplayFolder>,
    reference_folders: Vec<PathBuf>,
    /// Handed to the watcher, so new replays queue up with the other events.
    events: Sender<WorkerEvent>,
}

impl Worker {
    fn run(mut self, events: &Receiver<WorkerEvent>) {
        let mut store = match Store::open(&self.database) {
            Ok(store) => store,
            Err(error) => return self.finish_with_error(format!("opening the library: {error}")),
        };
        let settings = AnalysisSettings::default();
        self.import_folders(&mut store, &self.all_folders(), &settings);
        let mut watcher = self.watch();
        for event in events {
            match event {
                WorkerEvent::Replay(replay) => self.import_replay(&mut store, &replay, &settings),
                WorkerEvent::ReferenceFoldersChanged(folders) => {
                    // Stop watching first, so removed folders report nothing more.
                    drop(watcher.take());
                    self.change_reference_folders(&mut store, folders, &settings);
                    watcher = self.watch();
                }
                WorkerEvent::OwnFoldersChanged(folders) => {
                    drop(watcher.take());
                    self.change_own_folders(&mut store, folders, &settings);
                    watcher = self.watch();
                }
            }
        }
    }

    fn all_folders(&self) -> Vec<LibraryFolder> {
        let reference = self
            .reference_folders
            .iter()
            .map(|path| LibraryFolder::reference(path.clone()));
        self.own_folders
            .iter()
            .map(LibraryFolder::from)
            .chain(reference)
            .collect()
    }

    fn import_folders(
        &self,
        store: &mut Store,
        folders: &[LibraryFolder],
        settings: &AnalysisSettings,
    ) {
        let batches: Vec<(&LibraryFolder, Vec<PathBuf>)> = folders
            .iter()
            .map(|folder| (folder, folder.replay_files()))
            .collect();
        let total = batches.iter().map(|(_, files)| files.len()).sum::<usize>();
        self.update(|status| {
            status.is_importing = true;
            status.import_done = 0;
            status.import_total = u32::try_from(total).unwrap_or(u32::MAX);
        });
        let mut last_told = Instant::now();
        let mut last_reload = Instant::now();
        let mut has_unshown_games = false;
        for (folder, files) in &batches {
            let on_outcome = |outcome: &ImportOutcome| {
                has_unshown_games |= !matches!(outcome, ImportOutcome::Unchanged);
                let should_reload =
                    has_unshown_games && last_reload.elapsed() >= GAMES_RELOAD_INTERVAL;
                self.change_status(|status| {
                    status.import_done += 1;
                    count_outcome(status, outcome);
                    if should_reload {
                        status.games_version += 1;
                    }
                });
                if should_reload {
                    has_unshown_games = false;
                    last_reload = Instant::now();
                }
                if should_reload || last_told.elapsed() >= PROGRESS_INTERVAL {
                    self.tell_ui();
                    last_told = Instant::now();
                }
            };
            if let Err(error) = import_files(store, files, folder.source, settings, on_outcome) {
                self.update(|status| status.last_error = Some(error.to_string()));
            }
        }
        self.update(|status| status.is_importing = false);
    }

    fn import_replay(&self, store: &mut Store, replay: &NewReplay, settings: &AnalysisSettings) {
        match import_file(store, &replay.path, replay.source, settings) {
            Ok(ImportOutcome::Unchanged) => {}
            Ok(outcome) => self.update(|status| count_outcome(status, &outcome)),
            Err(error) => self.update(|status| status.last_error = Some(error.to_string())),
        }
    }

    fn change_reference_folders(
        &mut self,
        store: &mut Store,
        folders: Vec<PathBuf>,
        settings: &AnalysisSettings,
    ) {
        for removed in self
            .reference_folders
            .iter()
            .filter(|old| !folders.contains(old))
        {
            if let Err(error) = store.remove_reference_folder(removed) {
                self.update(|status| status.last_error = Some(error.to_string()));
            }
        }
        let added: Vec<LibraryFolder> = folders
            .iter()
            .filter(|new| !self.reference_folders.contains(new))
            .map(|path| LibraryFolder::reference(path.clone()))
            .collect();
        self.reference_folders = folders;
        let texts = path_texts(&self.reference_folders);
        self.update(|status| status.reference_folders = texts);
        self.import_folders(store, &added, settings);
    }

    /// Forgets the games of folders left out (the files stay) and imports the newly included.
    fn change_own_folders(
        &mut self,
        store: &mut Store,
        folders: Vec<ReplayFolder>,
        settings: &AnalysisSettings,
    ) {
        for removed in self.own_folders.iter().filter(|old| !folders.contains(old)) {
            if let Err(error) = store.remove_own_folder(&removed.path) {
                self.update(|status| status.last_error = Some(error.to_string()));
            }
        }
        let added: Vec<LibraryFolder> = folders
            .iter()
            .filter(|new| !self.own_folders.contains(new))
            .map(LibraryFolder::from)
            .collect();
        self.own_folders = folders;
        let infos = self.own_folders.iter().map(folder_info).collect();
        self.update(|status| status.folders = infos);
        self.import_folders(store, &added, settings);
    }

    fn watch(&self) -> Option<ReplayWatcher> {
        let events = self.events.clone();
        let on_replay = move |replay| {
            // Fails only once the worker is gone, when nothing is left to import into.
            let _ = events.send(WorkerEvent::Replay(replay));
        };
        // A missing folder (e.g. an unplugged drive) would fail the whole watcher.
        let mut folders = self.all_folders();
        folders.retain(|folder| folder.path.is_dir());
        match ReplayWatcher::start(&folders, on_replay) {
            Ok(watcher) => {
                self.update(|status| status.is_watching = true);
                Some(watcher)
            }
            Err(error) => {
                self.update(|status| {
                    status.is_watching = false;
                    status.last_error = Some(format!("watching replay folders: {error}"));
                });
                None
            }
        }
    }

    fn finish_with_error(&self, message: String) {
        self.update(|status| {
            status.is_importing = false;
            status.last_error = Some(message);
        });
    }

    /// Applies a change to the shared status and tells the UI to show it and reload its games.
    /// These changes are rare (an import's end, a new replay, folder changes, errors), so the
    /// reload costs little; import progress goes through [`Self::change_status`] instead.
    fn update(&self, change: impl FnOnce(&mut LibraryStatus)) {
        self.change_status(|status| {
            change(status);
            status.games_version += 1;
        });
        self.tell_ui();
    }

    /// Applies a change to the shared status without telling the UI.
    fn change_status(&self, change: impl FnOnce(&mut LibraryStatus)) {
        let mut status = lock_recovering(&self.status);
        change(&mut status);
    }

    fn tell_ui(&self) {
        let snapshot = lock_recovering(&self.status).clone();
        if let Err(error) = self.app.emit(LIBRARY_CHANGED_EVENT, snapshot) {
            eprintln!("failed to notify the UI: {error}");
        }
    }
}

fn count_outcome(status: &mut LibraryStatus, outcome: &ImportOutcome) {
    match outcome {
        ImportOutcome::Imported(_) => status.imported += 1,
        ImportOutcome::Failed(_) => status.failed += 1,
        ImportOutcome::Unchanged => {}
    }
}
