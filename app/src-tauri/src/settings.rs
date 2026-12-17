//! Which games the app includes: game modes, 1v1 matchups and how far back; and which part of a game
//! the stats cover. Games are always imported; these only decide what the lists and trends show, so
//! changing them needs no re-import.
//! Also the Live tab's layout, after how many losses in a row a break is suggested, and how the
//! games and opponents lists are sorted.

use crate::game_time::{GamePhases, GameTime};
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
const GAME_TIME_SETTING: &str = "filter.game_time";
const GAME_PHASES_SETTING: &str = "filter.game_phases";
const LIVE_ALIGN_SETTING: &str = "live.align";
const TILT_STREAK_SETTING: &str = "session.tilt_streak";
/// `metric:since_unix:games`, empty when there is no goal.
const FOCUS_GOAL_SETTING: &str = "stats.focus_goal";
const FOCUS_GOAL_SEPARATOR: char = ':';
const MAX_FOCUS_GOAL_GAMES: u32 = 100;
/// Metric keys are short camelCase names, e.g. `supplyBlocked`.
const MAX_METRIC_KEY_LENGTH: usize = 40;
/// Mirrors `session.ts`; 0 turns the suggestion off.
const DEFAULT_TILT_STREAK: u32 = 3;
const MAX_TILT_STREAK: u32 = 10;
/// Stored as "date:desc" or "map:asc".
const GAMES_SORT_SETTING: &str = "list.games_sort";
const OPPONENTS_SORT_SETTING: &str = "list.opponents_sort";
const SORT_SEPARATOR: char = ':';
const DESCENDING: &str = "desc";
const ASCENDING: &str = "asc";
/// Mirror `listSort.ts`.
const GAMES_SORT_KEYS: &[&str] = &["date", "map", "opponent", "opponentRace"];
const OPPONENTS_SORT_KEYS: &[&str] = &["recent", "games", "name", "race"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameFilters {
    /// 2v2 and larger; off by default, since the app is built around 1v1.
    pub include_team_games: bool,
    /// 1v1 matchups to leave out, e.g. "PvT". Listing the hidden ones means a matchup
    /// played for the first time shows up without a visit to the settings.
    pub hidden_matchups: Vec<String>,
    pub recency: Recency,
    /// The part of each game the stats cover.
    pub game_time: GameTime,
    pub game_phases: GamePhases,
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
    let game_time = read(GAME_TIME_SETTING)?
        .map(|value| GameTime::from_setting(&value))
        .unwrap_or(GameTime::Whole);
    let game_phases = read(GAME_PHASES_SETTING)?
        .map(|value| GamePhases::from_setting(&value))
        .unwrap_or_default();
    Ok(GameFilters {
        include_team_games,
        hidden_matchups,
        recency,
        game_time,
        game_phases,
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
    if !filters.game_time.is_valid() {
        return Err("the game minutes must run from earlier to later".to_owned());
    }
    if !filters.game_phases.is_valid() {
        return Err(
            "the late game must start after the mid game, which starts after minute 0".to_owned(),
        );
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
        .and_then(|()| store.set_setting(GAME_TIME_SETTING, &filters.game_time.to_setting()))
        .and_then(|()| store.set_setting(GAME_PHASES_SETTING, &filters.game_phases.to_setting()))
        .map_err(|error| error.to_string())
}

/// Which side of the Live tab the build guide sits on: the side nearer the main screen, for players
/// whose second monitor is beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LiveAlign {
    Left,
    Right,
}

impl LiveAlign {
    fn to_setting(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// Anything else, including no value yet, means the original layout.
    fn from_setting(text: Option<&str>) -> Self {
        if text == Some("right") {
            Self::Right
        } else {
            Self::Left
        }
    }
}

#[tauri::command]
pub fn live_align(library: State<'_, Library>) -> Result<LiveAlign, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let value = store
        .setting(LIVE_ALIGN_SETTING)
        .map_err(|error| error.to_string())?;
    Ok(LiveAlign::from_setting(value.as_deref()))
}

#[tauri::command]
pub fn set_live_align(library: State<'_, Library>, align: LiveAlign) -> Result<(), String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    store
        .set_setting(LIVE_ALIGN_SETTING, align.to_setting())
        .map_err(|error| error.to_string())
}

/// Losses in a row after which a break is suggested; unreadable means the default.
fn tilt_streak_from_setting(text: Option<&str>) -> u32 {
    text.and_then(|text| text.parse().ok())
        .filter(|count| *count <= MAX_TILT_STREAK)
        .unwrap_or(DEFAULT_TILT_STREAK)
}

#[tauri::command]
pub fn tilt_streak(library: State<'_, Library>) -> Result<u32, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let value = store
        .setting(TILT_STREAK_SETTING)
        .map_err(|error| error.to_string())?;
    Ok(tilt_streak_from_setting(value.as_deref()))
}

#[tauri::command]
pub fn set_tilt_streak(library: State<'_, Library>, count: u32) -> Result<(), String> {
    if count > MAX_TILT_STREAK {
        return Err(format!("losses in a row must be 0–{MAX_TILT_STREAK}"));
    }
    let store = library.store.lock().map_err(|error| error.to_string())?;
    store
        .set_setting(TILT_STREAK_SETTING, &count.to_string())
        .map_err(|error| error.to_string())
}

/// One metric to work on over the next games, from a point in time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusGoal {
    /// A key of the app's metric list, e.g. `supplyBlocked`.
    pub metric: String,
    /// Games after this count towards the goal.
    pub since_unix: i64,
    pub games: u32,
}

impl FocusGoal {
    fn validate(&self) -> Result<(), String> {
        let is_key = !self.metric.is_empty()
            && self.metric.len() <= MAX_METRIC_KEY_LENGTH
            && self
                .metric
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric());
        if !is_key {
            return Err(format!("not a metric: {:?}", self.metric));
        }
        if !(1..=MAX_FOCUS_GOAL_GAMES).contains(&self.games) {
            return Err(format!("games must be 1–{MAX_FOCUS_GOAL_GAMES}"));
        }
        Ok(())
    }

    fn to_setting(&self) -> String {
        let separator = FOCUS_GOAL_SEPARATOR;
        format!(
            "{}{separator}{}{separator}{}",
            self.metric, self.since_unix, self.games
        )
    }

    /// `None` for no goal; an unreadable value counts as none.
    fn from_setting(text: Option<&str>) -> Option<Self> {
        let mut parts = text?.split(FOCUS_GOAL_SEPARATOR);
        let goal = Self {
            metric: parts.next()?.to_owned(),
            since_unix: parts.next()?.parse().ok()?,
            games: parts.next()?.parse().ok()?,
        };
        goal.validate().ok().map(|()| goal)
    }
}

#[tauri::command]
pub fn focus_goal(library: State<'_, Library>) -> Result<Option<FocusGoal>, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let value = store
        .setting(FOCUS_GOAL_SETTING)
        .map_err(|error| error.to_string())?;
    Ok(FocusGoal::from_setting(value.as_deref()))
}

/// `None` clears the goal.
#[tauri::command]
pub fn set_focus_goal(library: State<'_, Library>, goal: Option<FocusGoal>) -> Result<(), String> {
    if let Some(goal) = &goal {
        goal.validate()?;
    }
    let value = goal.as_ref().map(FocusGoal::to_setting).unwrap_or_default();
    let store = library.store.lock().map_err(|error| error.to_string())?;
    store
        .set_setting(FOCUS_GOAL_SETTING, &value)
        .map_err(|error| error.to_string())
}

/// A list's sort column and direction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListSort {
    pub key: String,
    pub is_descending: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListSorts {
    pub games: ListSort,
    pub opponents: ListSort,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortedList {
    Games,
    Opponents,
}

impl SortedList {
    fn setting(self) -> &'static str {
        match self {
            Self::Games => GAMES_SORT_SETTING,
            Self::Opponents => OPPONENTS_SORT_SETTING,
        }
    }

    fn keys(self) -> &'static [&'static str] {
        match self {
            Self::Games => GAMES_SORT_KEYS,
            Self::Opponents => OPPONENTS_SORT_KEYS,
        }
    }

    /// Newest first: the first key, descending.
    fn default_sort(self) -> ListSort {
        ListSort {
            key: self.keys()[0].to_owned(),
            is_descending: true,
        }
    }

    fn is_valid(self, sort: &ListSort) -> bool {
        self.keys().contains(&sort.key.as_str())
    }

    /// Anything unreadable, including no value yet, means the default.
    fn sort_from_setting(self, text: Option<&str>) -> ListSort {
        text.and_then(|text| text.split_once(SORT_SEPARATOR))
            .and_then(|(key, direction)| {
                let is_descending = match direction {
                    DESCENDING => true,
                    ASCENDING => false,
                    _ => return None,
                };
                Some(ListSort {
                    key: key.to_owned(),
                    is_descending,
                })
            })
            .filter(|sort| self.is_valid(sort))
            .unwrap_or_else(|| self.default_sort())
    }
}

fn sort_to_setting(sort: &ListSort) -> String {
    let direction = if sort.is_descending {
        DESCENDING
    } else {
        ASCENDING
    };
    format!("{}{SORT_SEPARATOR}{direction}", sort.key)
}

#[tauri::command]
pub fn list_sorts(library: State<'_, Library>) -> Result<ListSorts, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let read = |list: SortedList| -> Result<ListSort, String> {
        let value = store
            .setting(list.setting())
            .map_err(|error| error.to_string())?;
        Ok(list.sort_from_setting(value.as_deref()))
    };
    Ok(ListSorts {
        games: read(SortedList::Games)?,
        opponents: read(SortedList::Opponents)?,
    })
}

#[tauri::command]
pub fn set_list_sort(
    library: State<'_, Library>,
    list: SortedList,
    sort: ListSort,
) -> Result<(), String> {
    if !list.is_valid(&sort) {
        return Err(format!("not a way to sort that list: {:?}", sort.key));
    }
    let store = library.store.lock().map_err(|error| error.to_string())?;
    store
        .set_setting(list.setting(), &sort_to_setting(&sort))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_sort_round_trips_and_bad_values_mean_newest_first() {
        let sort = ListSort {
            key: "opponentRace".to_owned(),
            is_descending: false,
        };
        let text = sort_to_setting(&sort);
        assert_eq!(SortedList::Games.sort_from_setting(Some(&text)), sort);
        for bad in [
            None,
            Some("map"),
            Some("map:up"),
            Some("race:asc"),
            Some(""),
        ] {
            assert_eq!(
                SortedList::Games.sort_from_setting(bad),
                SortedList::Games.default_sort()
            );
        }
        assert_eq!(SortedList::Opponents.default_sort().key, "recent");
    }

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

    #[test]
    fn focus_goal_round_trips_and_rejects_bad_values() {
        let goal = FocusGoal {
            metric: "supplyBlocked".into(),
            since_unix: 1_796_000_000,
            games: 20,
        };
        assert_eq!(
            FocusGoal::from_setting(Some(&goal.to_setting())),
            Some(goal)
        );
        for bad in [
            None,
            Some(""),
            Some("x:y:20"),
            Some("apm:1:0"),
            Some("a b:1:5"),
        ] {
            assert_eq!(FocusGoal::from_setting(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn tilt_streak_defaults_when_missing_or_bad() {
        assert_eq!(tilt_streak_from_setting(Some("0")), 0);
        assert_eq!(tilt_streak_from_setting(Some("5")), 5);
        for bad in [None, Some(""), Some("-1"), Some("11"), Some("three")] {
            assert_eq!(
                tilt_streak_from_setting(bad),
                DEFAULT_TILT_STREAK,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn live_align_round_trips_and_other_values_mean_left() {
        for align in [LiveAlign::Left, LiveAlign::Right] {
            assert_eq!(LiveAlign::from_setting(Some(align.to_setting())), align);
        }
        for other in [None, Some(""), Some("Right"), Some("centre")] {
            assert_eq!(LiveAlign::from_setting(other), LiveAlign::Left, "{other:?}");
        }
    }
}
