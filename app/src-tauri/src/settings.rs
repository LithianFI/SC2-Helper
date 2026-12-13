//! Which games the app includes: game modes and 1v1 matchups. Games are always imported;
//! these only decide what the lists and trends show, so changing them needs no re-import.

use crate::library::Library;
use serde::{Deserialize, Serialize};
use tauri::State;

const INCLUDE_TEAM_GAMES_SETTING: &str = "filter.include_team_games";
const HIDDEN_MATCHUPS_SETTING: &str = "filter.hidden_matchups";
const LIST_SEPARATOR: char = ',';

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameFilters {
    /// 2v2 and larger; off by default, since the app is built around 1v1.
    pub include_team_games: bool,
    /// 1v1 matchups to leave out, e.g. "PvT". Listing the hidden ones means a matchup
    /// played for the first time shows up without a visit to the settings.
    pub hidden_matchups: Vec<String>,
}

#[tauri::command]
pub fn game_filters(library: State<'_, Library>) -> Result<GameFilters, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let read = |key| store.setting(key).map_err(|error| error.to_string());
    let include_team_games = read(INCLUDE_TEAM_GAMES_SETTING)?.is_some_and(|value| value == "true");
    let hidden_matchups = read(HIDDEN_MATCHUPS_SETTING)?
        .map(|value| {
            value
                .split(LIST_SEPARATOR)
                .filter(|matchup| !matchup.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    Ok(GameFilters {
        include_team_games,
        hidden_matchups,
    })
}

#[tauri::command]
pub fn set_game_filters(library: State<'_, Library>, filters: GameFilters) -> Result<(), String> {
    if let Some(bad) = filters
        .hidden_matchups
        .iter()
        .find(|matchup| matchup.contains(LIST_SEPARATOR))
    {
        return Err(format!("not a matchup: {bad:?}"));
    }
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let include = if filters.include_team_games {
        "true"
    } else {
        "false"
    };
    let hidden = filters.hidden_matchups.join(&LIST_SEPARATOR.to_string());
    store
        .set_setting(INCLUDE_TEAM_GAMES_SETTING, include)
        .and_then(|()| store.set_setting(HIDDEN_MATCHUPS_SETTING, &hidden))
        .map_err(|error| error.to_string())
}
