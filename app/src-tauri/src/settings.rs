//! Which games the app includes: game modes, 1v1 matchups and how far back. Games are always imported;
//! these only decide what the lists and trends show, so changing them needs no re-import.

use crate::library::Library;
use sc2_store::{GameModes, Store, StoreResult};
use serde::{Deserialize, Serialize};
use tauri::State;

const INCLUDE_TEAM_GAMES_SETTING: &str = "filter.include_team_games";
const HIDDEN_MATCHUPS_SETTING: &str = "filter.hidden_matchups";
/// Stored as "all" or "days:30".
const RECENCY_SETTING: &str = "filter.recency";
const RECENCY_SEPARATOR: char = ':';
/// Ten years; anything larger is a typo.
const MAX_RECENCY_COUNT: u32 = 3650;
const LIST_SEPARATOR: char = ',';

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameFilters {
    /// 2v2 and larger; off by default, since the app is built around 1v1.
    pub include_team_games: bool,
    /// 1v1 matchups to leave out, e.g. "PvT". Listing the hidden ones means a matchup
    /// played for the first time shows up without a visit to the settings.
    pub hidden_matchups: Vec<String>,
    pub recency: Recency,
}

/// How far back the lists and trends look. Trends' own "last N games" choice applies within it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Recency {
    All,
    Days { count: u32 },
}

impl Recency {
    fn to_setting(self) -> String {
        match self {
            Self::All => "all".to_owned(),
            Self::Days { count } => format!("days{RECENCY_SEPARATOR}{count}"),
        }
    }

    /// Anything unreadable means every game, so a bad value never hides games.
    fn from_setting(text: &str) -> Self {
        text.split_once(RECENCY_SEPARATOR)
            .filter(|(kind, _)| *kind == "days")
            .and_then(|(_, count)| count.parse().ok())
            .map(|count| Self::Days { count })
            .filter(|recency| recency.is_valid())
            .unwrap_or(Self::All)
    }

    fn is_valid(self) -> bool {
        match self {
            Self::All => true,
            Self::Days { count } => (1..=MAX_RECENCY_COUNT).contains(&count),
        }
    }
}

/// Whether team games count, for the opponent database (filtered in the backend).
pub fn game_modes(store: &Store) -> StoreResult<GameModes> {
    let include = store.setting(INCLUDE_TEAM_GAMES_SETTING)?;
    Ok(if is_on(include.as_deref()) {
        GameModes::WithTeamGames
    } else {
        GameModes::OneVsOneOnly
    })
}

fn is_on(value: Option<&str>) -> bool {
    value == Some("true")
}

#[tauri::command]
pub fn game_filters(library: State<'_, Library>) -> Result<GameFilters, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let read = |key| store.setting(key).map_err(|error| error.to_string());
    let include_team_games = is_on(read(INCLUDE_TEAM_GAMES_SETTING)?.as_deref());
    let hidden_matchups = read(HIDDEN_MATCHUPS_SETTING)?
        .map(|value| {
            value
                .split(LIST_SEPARATOR)
                .filter(|matchup| !matchup.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let recency = read(RECENCY_SETTING)?
        .map(|value| Recency::from_setting(&value))
        .unwrap_or(Recency::All);
    Ok(GameFilters {
        include_team_games,
        hidden_matchups,
        recency,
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
    if !filters.recency.is_valid() {
        return Err(format!("the time range must be 1 to {MAX_RECENCY_COUNT}"));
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
        .and_then(|()| store.set_setting(RECENCY_SETTING, &filters.recency.to_setting()))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recency_round_trips_and_bad_values_mean_all() {
        for recency in [Recency::All, Recency::Days { count: 30 }] {
            assert_eq!(Recency::from_setting(&recency.to_setting()), recency);
        }
        for bad in [
            "",
            "days",
            "days:",
            "days:0",
            "days:-3",
            "weeks:2",
            "games:5",
            "days:99999",
        ] {
            assert_eq!(Recency::from_setting(bad), Recency::All, "{bad:?}");
        }
        assert!(!Recency::Days { count: 0 }.is_valid());
    }
}
