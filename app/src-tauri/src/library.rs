//! Keeps the replay library current: imports all found folders at startup, then
//! imports new replays as the watcher reports them. Runs on its own thread with its
//! own database connection, and tells the UI through the `library-changed` event.

use sc2_analysis::AnalysisSettings;
use sc2_library::{
    ImportOutcome, ReplayFolder, ReplayWatcher, default_starcraft_dirs, import_file, import_folder,
    replay_folders,
};
use sc2_store::Store;
use serde::Serialize;
use std::path::{Path, PathBuf};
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
    pub is_importing: bool,
    pub is_watching: bool,
    pub imported: u32,
    pub failed: u32,
    pub last_error: Option<String>,
}

/// Shared with commands; the store here is the UI's read connection.
pub struct Library {
    pub store: Mutex<Store>,
    pub status: Arc<Mutex<LibraryStatus>>,
    pub folders: Vec<ReplayFolder>,
}

pub fn start(app: &AppHandle, data_dir: &Path) -> Result<Library, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(data_dir)?;
    let database = database_path(data_dir);
    let store = Store::open(&database)?;
    let folders: Vec<ReplayFolder> = default_starcraft_dirs()
        .iter()
        .flat_map(|dir| replay_folders(dir))
        .collect();
    let status = Arc::new(Mutex::new(LibraryStatus {
        folders: folders.iter().map(folder_info).collect(),
        is_importing: true,
        ..LibraryStatus::default()
    }));

    let worker = Worker {
        app: app.clone(),
        status: Arc::clone(&status),
        database,
        folders: folders.clone(),
    };
    std::thread::spawn(move || worker.run());
    Ok(Library {
        store: Mutex::new(store),
        status,
        folders,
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

struct Worker {
    app: AppHandle,
    status: Arc<Mutex<LibraryStatus>>,
    database: PathBuf,
    folders: Vec<ReplayFolder>,
}

impl Worker {
    fn run(self) {
        let mut store = match Store::open(&self.database) {
            Ok(store) => store,
            Err(error) => return self.finish_with_error(format!("opening the library: {error}")),
        };
        let settings = AnalysisSettings::default();
        self.import_all(&mut store, &settings);
        self.watch(&mut store, &settings);
    }

    fn import_all(&self, store: &mut Store, settings: &AnalysisSettings) {
        for folder in &self.folders {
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

    fn watch(&self, store: &mut Store, settings: &AnalysisSettings) {
        let (_watcher, new_replays) = match ReplayWatcher::start(&self.folders) {
            Ok(started) => started,
            Err(error) => {
                return self.finish_with_error(format!("watching replay folders: {error}"));
            }
        };
        self.update(|status| status.is_watching = true);
        for replay in new_replays {
            match import_file(store, &replay.path, replay.owner, settings) {
                Ok(ImportOutcome::Imported(_)) => self.update(|status| status.imported += 1),
                Ok(ImportOutcome::Failed(_)) => self.update(|status| status.failed += 1),
                Ok(ImportOutcome::Unchanged) => {}
                Err(error) => self.update(|status| status.last_error = Some(error.to_string())),
            }
        }
        self.update(|status| status.is_watching = false);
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
