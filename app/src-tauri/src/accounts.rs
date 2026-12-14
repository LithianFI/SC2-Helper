//! The owner's own replay folders: which StarCraft II documents folders are searched (found
//! automatically, plus any added by hand) and which Battle.net accounts in them are included.
//! Several people can share a PC, each with their own account; leaving one out removes its
//! games from the library (the files stay), and including it again re-imports them.

use crate::library::{Library, WorkerEvent};
use sc2_library::{
    ReplayFolder, default_starcraft_dirs, is_starcraft_dir, profile_name, replay_folders,
};
use sc2_store::{Store, StoreResult};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::State;

/// Account folder names (numbers). The left-out ones are kept, so a newly found account is included.
const EXCLUDED_ACCOUNTS_SETTING: &str = "library.excluded_accounts";
const ACCOUNT_SEPARATOR: char = ',';
/// StarCraft II documents folders added by hand, for when the usual places do not have it.
const STARCRAFT_FOLDERS_SETTING: &str = "library.starcraft_folders";
const FOLDER_SEPARATOR: char = '\n';
/// What a picked Documents folder holds the game's folder as.
const STARCRAFT_DIR: &str = "StarCraft II";

/// The included profiles' replay folders; shared with the live poller, which needs the owners.
pub type SharedFolders = Arc<Mutex<Vec<ReplayFolder>>>;

/// Every profile found, included or not, and the folders searched.
pub struct FoundFolders {
    pub starcraft_dirs: Vec<StarcraftDir>,
    pub profiles: Vec<ReplayFolder>,
}

pub struct StarcraftDir {
    pub path: PathBuf,
    pub is_added: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountsView {
    pub starcraft_folders: Vec<StarcraftFolderRow>,
    pub accounts: Vec<AccountRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StarcraftFolderRow {
    pub path: String,
    /// Added by hand, so it can be removed; found ones cannot.
    pub is_added: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountRow {
    pub id: String,
    pub is_included: bool,
    pub profiles: Vec<ProfileRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRow {
    pub toon: String,
    pub region: u8,
    /// From the newest replay; `None` when there is none readable yet.
    pub name: Option<String>,
    pub path: String,
}

/// Searches the usual places, `documents_dir` (the system's Documents folder) and the added folders.
pub fn find(store: &Store, documents_dir: Option<&Path>) -> StoreResult<FoundFolders> {
    let added = added_dirs(store)?;
    let mut starcraft_dirs: Vec<StarcraftDir> = default_starcraft_dirs(documents_dir)
        .into_iter()
        .map(|path| StarcraftDir {
            path,
            is_added: false,
        })
        .collect();
    for path in added {
        if !starcraft_dirs
            .iter()
            .any(|dir| is_same_dir(&dir.path, &path))
        {
            starcraft_dirs.push(StarcraftDir {
                path,
                is_added: true,
            });
        }
    }
    let profiles = starcraft_dirs
        .iter()
        .flat_map(|dir| replay_folders(&dir.path))
        .collect();
    Ok(FoundFolders {
        starcraft_dirs,
        profiles,
    })
}

/// The found profiles whose account is not left out.
pub fn included(store: &Store, found: &FoundFolders) -> StoreResult<Vec<ReplayFolder>> {
    let excluded = excluded_accounts(store)?;
    Ok(found
        .profiles
        .iter()
        .filter(|folder| !excluded.contains(&folder.account))
        .cloned()
        .collect())
}

/// Async so reading the profiles' names (a replay each) runs off the UI thread.
#[tauri::command]
pub async fn list_accounts(library: State<'_, Library>) -> Result<AccountsView, String> {
    let (found, excluded) = {
        let store = library.store.lock().map_err(|error| error.to_string())?;
        let found =
            find(&store, library.documents_dir.as_deref()).map_err(|error| error.to_string())?;
        (
            found,
            excluded_accounts(&store).map_err(|error| error.to_string())?,
        )
    };
    Ok(AccountsView {
        starcraft_folders: found
            .starcraft_dirs
            .iter()
            .map(starcraft_folder_row)
            .collect(),
        accounts: account_rows(&found.profiles, &excluded),
    })
}

#[tauri::command]
pub fn set_account_included(
    library: State<'_, Library>,
    account: String,
    is_included: bool,
) -> Result<(), String> {
    change_settings(&library, |store| {
        let mut excluded = excluded_accounts(store)?;
        excluded.retain(|existing| *existing != account);
        if !is_included {
            excluded.push(account.clone());
        }
        let value = excluded.join(&ACCOUNT_SEPARATOR.to_string());
        store.set_setting(EXCLUDED_ACCOUNTS_SETTING, &value)?;
        Ok(Ok(()))
    })
}

/// Accepts the StarCraft II folder itself or the Documents folder holding it.
#[tauri::command]
pub fn add_starcraft_folder(library: State<'_, Library>, path: String) -> Result<(), String> {
    let picked = Path::new(&path)
        .canonicalize()
        .map_err(|error| format!("{path}: {error}"))?;
    let folder = [picked.clone(), picked.join(STARCRAFT_DIR)]
        .into_iter()
        .find(|candidate| is_starcraft_dir(candidate))
        .ok_or_else(|| {
            format!(
                "{} is not a StarCraft II folder (it should hold an Accounts folder)",
                picked.display()
            )
        })?;
    if folder.to_string_lossy().contains(FOLDER_SEPARATOR) {
        return Err("folder names with line breaks are not supported".to_owned());
    }
    let reference = {
        let store = library.store.lock().map_err(|error| error.to_string())?;
        crate::reference::saved_folders(&store).map_err(|error| error.to_string())?
    };
    if let Some(overlap) = reference.iter().find(|reference| {
        replay_folders(&folder)
            .iter()
            .any(|own| crate::reference::overlaps(&own.path, reference))
    }) {
        return Err(format!(
            "{} overlaps the reference folder {}",
            folder.display(),
            overlap.display()
        ));
    }
    change_settings(&library, |store| {
        let found = find(store, library.documents_dir.as_deref())?;
        if found
            .starcraft_dirs
            .iter()
            .any(|dir| is_same_dir(&dir.path, &folder))
        {
            return Ok(Err(format!("{} is already searched", folder.display())));
        }
        let mut added = added_dirs(store)?;
        added.push(folder.clone());
        save_added_dirs(store, &added)?;
        Ok(Ok(()))
    })
}

/// Its accounts' games leave the library; the replay files stay.
#[tauri::command]
pub fn remove_starcraft_folder(library: State<'_, Library>, path: String) -> Result<(), String> {
    let folder = PathBuf::from(path);
    change_settings(&library, |store| {
        let mut added = added_dirs(store)?;
        added.retain(|existing| *existing != folder);
        save_added_dirs(store, &added)?;
        Ok(Ok(()))
    })
}

/// Applies a settings change, finds the folders again and tells the worker. The store lock
/// keeps changes in order. The inner `Result` is a refusal, the outer one a store failure.
fn change_settings(
    library: &Library,
    change: impl FnOnce(&Store) -> StoreResult<Result<(), String>>,
) -> Result<(), String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    change(&store).map_err(|error| error.to_string())??;
    let found =
        find(&store, library.documents_dir.as_deref()).map_err(|error| error.to_string())?;
    let included = included(&store, &found).map_err(|error| error.to_string())?;
    *library.folders.lock().map_err(|error| error.to_string())? = included.clone();
    *library.found.lock().map_err(|error| error.to_string())? = found.profiles;
    library
        .worker
        .send(WorkerEvent::OwnFoldersChanged(included))
        .map_err(|_| "the library worker has stopped".to_owned())
}

fn excluded_accounts(store: &Store) -> StoreResult<Vec<String>> {
    Ok(store
        .setting(EXCLUDED_ACCOUNTS_SETTING)?
        .map(|value| {
            value
                .split(ACCOUNT_SEPARATOR)
                .filter(|account| !account.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default())
}

fn added_dirs(store: &Store) -> StoreResult<Vec<PathBuf>> {
    Ok(store
        .setting(STARCRAFT_FOLDERS_SETTING)?
        .map(|value| {
            value
                .split(FOLDER_SEPARATOR)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default())
}

fn save_added_dirs(store: &Store, dirs: &[PathBuf]) -> StoreResult<()> {
    let value = dirs
        .iter()
        .map(|dir| dir.to_string_lossy())
        .collect::<Vec<_>>()
        .join(&FOLDER_SEPARATOR.to_string());
    store.set_setting(STARCRAFT_FOLDERS_SETTING, &value)
}

/// Links and differently written paths count as the same folder.
fn is_same_dir(first: &Path, second: &Path) -> bool {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    real(first) == real(second)
}

fn starcraft_folder_row(dir: &StarcraftDir) -> StarcraftFolderRow {
    StarcraftFolderRow {
        path: dir.path.to_string_lossy().into_owned(),
        is_added: dir.is_added,
    }
}

/// One row per account, in the order found; an account in two searched folders shows once.
fn account_rows(profiles: &[ReplayFolder], excluded: &[String]) -> Vec<AccountRow> {
    let mut rows: Vec<AccountRow> = Vec::new();
    for folder in profiles {
        let profile = ProfileRow {
            toon: folder.toon.to_string(),
            region: folder.toon.region,
            name: profile_name(folder),
            path: folder.path.to_string_lossy().into_owned(),
        };
        match rows.iter_mut().find(|row| row.id == folder.account) {
            Some(row) => row.profiles.push(profile),
            None => rows.push(AccountRow {
                id: folder.account.clone(),
                is_included: !excluded.contains(&folder.account),
                profiles: vec![profile],
            }),
        }
    }
    rows
}
