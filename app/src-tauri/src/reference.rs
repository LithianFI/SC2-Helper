//! Reference games, such as pro replay packs: the folders they come from, and their list.
//! The folder list is kept in the store's settings; the library worker imports and watches it.

use crate::commands::{GameRow, TagRow, tag_row, to_row};
use crate::library::{Library, WorkerEvent};
use sc2_store::{ReferenceGame, ReferencePlayer, Store, StoreResult};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::State;

const REFERENCE_FOLDERS_SETTING: &str = "library.reference_folders";
/// Reference rows belong to no profile.
const REFERENCE_OWNER: &str = "";
/// Paths may hold commas, but not line breaks in practice.
const FOLDER_SEPARATOR: char = '\n';

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceGameRow {
    pub id: i64,
    pub map: String,
    pub ended_at_unix: i64,
    pub duration_seconds: f64,
    pub players: Vec<ReferencePlayerRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferencePlayerRow {
    /// The replay's player id, for opening the game from this player's view.
    pub player_id: u8,
    pub name: String,
    pub clan_tag: Option<String>,
    pub race: &'static str,
    pub result: &'static str,
    pub team: u8,
    pub matchup: String,
    pub tags: Vec<TagRow>,
}

pub fn saved_folders(store: &Store) -> StoreResult<Vec<PathBuf>> {
    Ok(store
        .setting(REFERENCE_FOLDERS_SETTING)?
        .map(|value| {
            value
                .split(FOLDER_SEPARATOR)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default())
}

#[tauri::command]
pub fn add_reference_folder(library: State<'_, Library>, path: String) -> Result<(), String> {
    let folder = Path::new(&path)
        .canonicalize()
        .map_err(|error| format!("{path}: {error}"))?;
    if !folder.is_dir() {
        return Err(format!("{path} is not a folder"));
    }
    let own_folders: Vec<PathBuf> = library
        .found
        .lock()
        .map_err(|error| error.to_string())?
        .iter()
        .map(|own| own.path.canonicalize().unwrap_or_else(|_| own.path.clone()))
        .collect();
    if let Some(own) = own_folders.iter().find(|own| overlaps(own, &folder)) {
        return Err(format!(
            "{} overlaps your own replay folder {}",
            folder.display(),
            own.display()
        ));
    }
    change_folders(&library, |folders| {
        if let Some(existing) = folders.iter().find(|existing| overlaps(existing, &folder)) {
            return Err(format!(
                "{} overlaps the reference folder {}",
                folder.display(),
                existing.display()
            ));
        }
        folders.push(folder);
        Ok(())
    })
}

/// Also removes the folder's games from the library; the replay files stay.
#[tauri::command]
pub fn remove_reference_folder(library: State<'_, Library>, path: String) -> Result<(), String> {
    let folder = PathBuf::from(path);
    change_folders(&library, |folders| {
        folders.retain(|existing| *existing != folder);
        Ok(())
    })
}

#[tauri::command]
pub fn list_reference_games(library: State<'_, Library>) -> Result<Vec<ReferenceGameRow>, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let games = store.reference_games().map_err(|error| error.to_string())?;
    Ok(games.into_iter().map(reference_game_row).collect())
}

/// Every player of every reference game as a row from that player's view, for benchmarks.
#[tauri::command]
pub fn list_reference_rows(library: State<'_, Library>) -> Result<Vec<GameRow>, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let games = store
        .reference_player_games()
        .map_err(|error| error.to_string())?;
    Ok(games
        .into_iter()
        .map(|game| to_row(REFERENCE_OWNER, game))
        .collect())
}

/// One folder inside the other, or the same: a file would belong to both.
pub fn overlaps(first: &Path, second: &Path) -> bool {
    first.starts_with(second) || second.starts_with(first)
}

/// Saves the changed list and tells the worker. The store lock keeps changes in order.
fn change_folders(
    library: &Library,
    change: impl FnOnce(&mut Vec<PathBuf>) -> Result<(), String>,
) -> Result<(), String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let mut folders = saved_folders(&store).map_err(|error| error.to_string())?;
    change(&mut folders)?;
    if folders
        .iter()
        .any(|folder| folder.to_string_lossy().contains(FOLDER_SEPARATOR))
    {
        return Err("folder names with line breaks are not supported".to_owned());
    }
    let value = folders
        .iter()
        .map(|folder| folder.to_string_lossy())
        .collect::<Vec<_>>()
        .join(&FOLDER_SEPARATOR.to_string());
    store
        .set_setting(REFERENCE_FOLDERS_SETTING, &value)
        .map_err(|error| error.to_string())?;
    library
        .worker
        .send(WorkerEvent::ReferenceFoldersChanged(folders))
        .map_err(|_| "the library worker has stopped".to_owned())
}

fn reference_game_row(game: ReferenceGame) -> ReferenceGameRow {
    ReferenceGameRow {
        id: game.id,
        map: game.map,
        ended_at_unix: game.ended_at_unix,
        duration_seconds: game.duration.as_seconds(),
        players: game.players.into_iter().map(reference_player_row).collect(),
    }
}

fn reference_player_row(player: ReferencePlayer) -> ReferencePlayerRow {
    ReferencePlayerRow {
        player_id: player.player_id,
        name: player.name,
        clan_tag: player.clan_tag,
        race: player.race.name(),
        result: player.result.name(),
        team: player.team,
        matchup: player.matchup,
        tags: player.tags.iter().map(|tag| tag_row(tag, true)).collect(),
    }
}
