//! Keeps the replay library current: imports all folders at startup, then imports new
//! replays as the watcher reports them, and follows changes to the reference folders.
//! Runs on its own thread with its own database connection, and tells the UI through
//! the `library-changed` event.

use sc2_analysis::AnalysisSettings;
use sc2_library::{
    ImportOutcome, LibraryFolder, NewReplay, ReplayFolder, ReplayWatcher, default_starcraft_dirs,
    import_file, import_folder, replay_folders,
};
use sc2_store::Store;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

pub const LIBRARY_CHANGED_EVENT: &str = "library-changed";
const DATABASE_FILE: &str = "library.sqlite";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderInfo {
    pub toon: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStatus {
    pub folders: Vec<FolderInfo>,
    /// Folders of reference games, such as pro replay packs.
    pub reference_folders: Vec<String>,
    pub is_importing: bool,
    pub is_watching: bool,
    pub imported: u32,
    pub failed: u32,
    pub last_error: Option<String>,
}

/// What the worker acts on, in arrival order.
pub enum WorkerEvent {
    Replay(NewReplay),
    /// The full new list; the worker imports added folders and forgets removed ones.
    ReferenceFoldersChanged(Vec<PathBuf>),
}

/// Shared with commands; the store here is the UI's read connection.
pub struct Library {
    pub store: Mutex<Store>,
    pub status: Arc<Mutex<LibraryStatus>>,
    /// The profiles' own replay folders, found at startup.
    pub folders: Vec<ReplayFolder>,
    pub worker: Sender<WorkerEvent>,
}

pub fn start(app: &AppHandle, data_dir: &Path) -> Result<Library, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(data_dir)?;
    let database = database_path(data_dir);
    let store = Store::open(&database)?;
    let folders: Vec<ReplayFolder> = default_starcraft_dirs()
        .iter()
        .flat_map(|dir| replay_folders(dir))
        .collect();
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
        own_folders: folders.iter().map(LibraryFolder::from).collect(),
        reference_folders,
        events: sender.clone(),
    };
    std::thread::spawn(move || worker.run(&events));
    Ok(Library {
        store: Mutex::new(store),
        status,
        folders,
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
    own_folders: Vec<LibraryFolder>,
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
            }
        }
    }

    fn all_folders(&self) -> Vec<LibraryFolder> {
        let reference = self
            .reference_folders
            .iter()
            .map(|path| LibraryFolder::reference(path.clone()));
        self.own_folders.iter().cloned().chain(reference).collect()
    }

    fn import_folders(
        &self,
        store: &mut Store,
        folders: &[LibraryFolder],
        settings: &AnalysisSettings,
    ) {
        self.update(|status| status.is_importing = true);
        for folder in folders {
            match import_folder(store, folder, settings) {
                Ok(summary) => self.update(|status| {
                    status.imported += summary.imported;
                    status.failed += summary.failed;
                }),
                Err(error) => self.update(|status| status.last_error = Some(error.to_string())),
            }
        }
        self.update(|status| status.is_importing = false);
    }

    fn import_replay(&self, store: &mut Store, replay: &NewReplay, settings: &AnalysisSettings) {
        match import_file(store, &replay.path, replay.source, settings) {
            Ok(ImportOutcome::Imported(_)) => self.update(|status| status.imported += 1),
            Ok(ImportOutcome::Failed(_)) => self.update(|status| status.failed += 1),
            Ok(ImportOutcome::Unchanged) => {}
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

    /// Applies a change to the shared status and tells the UI.
    fn update(&self, change: impl FnOnce(&mut LibraryStatus)) {
        let snapshot = {
            let mut status = self
                .status
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            change(&mut status);
            status.clone()
        };
        if let Err(error) = self.app.emit(LIBRARY_CHANGED_EVENT, snapshot) {
            eprintln!("failed to notify the UI: {error}");
        }
    }
}
