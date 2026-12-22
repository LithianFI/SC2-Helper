//! Follows the running game through the SC2 Client API, which the game serves on
//! `localhost:6119` while it runs. It has no push events, so callers poll [`ClientApi::poll`].

mod api;
mod builds;
mod cues;
mod reminders;
mod spoken;

pub use builds::{
    BuildError, BuildFileError, BuildOrder, BuildOrderStep, NewBuild, NewBuildStep,
    build_file_text, delete_build, is_matchup, load_builds, overwrite_build, parse_build,
    save_new_build,
};
pub use cues::{CUE_MERGE_SECONDS, CueTracker};
pub use reminders::{
    MIN_EVERY_SECONDS, REMINDER_HORIZON_SECONDS, Reminder, load_general_reminders,
    reminder_schedule, save_general_reminders,
};
pub use spoken::{joined_phrase, spoken_text};

use api::{ApiGame, ApiUi, LOADING_SCREEN, UNDECIDED, USER_PLAYER};
use sc2_model::Race;
use std::fmt;
use std::time::Duration;

const DEFAULT_BASE_URL: &str = "http://localhost:6119";
/// The API answers in milliseconds when up; a short timeout keeps polling responsive.
const REQUEST_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveRace {
    Known(Race),
    Random,
}

impl LiveRace {
    fn from_api(text: &str) -> Self {
        match text {
            "Prot" => Self::Known(Race::Protoss),
            "Terr" => Self::Known(Race::Terran),
            "Zerg" => Self::Known(Race::Zerg),
            "random" => Self::Random,
            _ => Self::Known(Race::Unknown),
        }
    }

    pub fn letter(self) -> char {
        match self {
            Self::Known(race) => race.letter(),
            Self::Random => 'R',
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Known(race) => race.name(),
            Self::Random => "Random",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LivePlayer {
    pub name: String,
    pub race: LiveRace,
    pub is_human: bool,
    pub is_decided: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePhase {
    Loading,
    Playing,
    /// On screen, but the result is in (e.g. the victory dialog is showing).
    Ended,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveGame {
    pub phase: GamePhase,
    pub is_replay: bool,
    /// The in-game clock, in seconds.
    pub display_time: f64,
    pub players: Vec<LivePlayer>,
    /// Index into `players` of the app's user, when recognised.
    pub me: Option<usize>,
}

impl LiveGame {
    /// E.g. "PvZ" from the user's side; `None` unless it is a 1v1 with the user in it.
    pub fn matchup(&self) -> Option<String> {
        let me = &self.players[self.me?];
        let opponent = self.opponent()?;
        Some(format!("{}v{}", me.race.letter(), opponent.race.letter()))
    }

    /// The other player of a 1v1 with the user in it.
    pub fn opponent(&self) -> Option<&LivePlayer> {
        let me = self.me?;
        if self.players.len() != 2 {
            return None;
        }
        self.players.get(1 - me)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LiveState {
    /// SC2 is not running (nothing answers on the API port).
    Offline,
    /// In the menus or on the score screen.
    Menus,
    Game(LiveGame),
}

#[derive(Debug)]
pub enum LiveError {
    Http(ureq::Error),
    /// The client answered with something other than the documented JSON.
    Json(&'static str, serde_json::Error),
}

impl fmt::Display for LiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(error) => write!(f, "SC2 Client API: {error}"),
            Self::Json(path, error) => {
                write!(f, "SC2 Client API {path}: unexpected answer: {error}")
            }
        }
    }
}

impl std::error::Error for LiveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Http(error) => Some(error),
            Self::Json(_, error) => Some(error),
        }
    }
}

pub struct ClientApi {
    agent: ureq::Agent,
    base_url: String,
}

impl Default for ClientApi {
    fn default() -> Self {
        Self::with_base_url(DEFAULT_BASE_URL)
    }
}

impl ClientApi {
    pub fn with_base_url(base_url: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(REQUEST_TIMEOUT))
            .build()
            .into();
        Self {
            agent,
            base_url: base_url.trim_end_matches('/').to_owned(),
        }
    }

    /// `my_names`: the user's in-game names, used to tell which player they are.
    pub fn poll(&self, my_names: &[String]) -> Result<LiveState, LiveError> {
        let ui: ApiUi = match self.get_json("/ui") {
            Err(LiveError::Http(error)) if is_offline(&error) => return Ok(LiveState::Offline),
            other => other?,
        };
        let game: ApiGame = self.get_json("/game")?;
        Ok(interpret(&ui, &game, my_names))
    }

    fn get_json<T: serde::de::DeserializeOwned>(&self, path: &'static str) -> Result<T, LiveError> {
        let body = self
            .agent
            .get(format!("{}{path}", self.base_url))
            .call()
            .and_then(|mut response| response.body_mut().read_to_string())
            .map_err(LiveError::Http)?;
        serde_json::from_str(&body).map_err(|error| LiveError::Json(path, error))
    }
}

/// Nothing listening, or SC2 still starting up: not an error, just no game.
fn is_offline(error: &ureq::Error) -> bool {
    matches!(
        error,
        ureq::Error::ConnectionFailed | ureq::Error::Io(_) | ureq::Error::Timeout(_)
    )
}

fn interpret(ui: &ApiUi, game: &ApiGame, my_names: &[String]) -> LiveState {
    let is_loading = ui
        .active_screens
        .iter()
        .any(|screen| screen == LOADING_SCREEN);
    let is_on_screen = ui.active_screens.is_empty();
    // In the menus /game still describes the previous game, so it is ignored there.
    if game.players.is_empty() || !(is_loading || is_on_screen) {
        return LiveState::Menus;
    }
    let players: Vec<LivePlayer> = game
        .players
        .iter()
        .map(|player| LivePlayer {
            name: player.name.clone(),
            race: LiveRace::from_api(&player.race),
            is_human: player.kind == USER_PLAYER,
            is_decided: player.result != UNDECIDED,
        })
        .collect();
    let me = find_me(&players, my_names);
    let is_decided = match me {
        Some(index) => players[index].is_decided,
        None => players.iter().any(|player| player.is_decided),
    };
    let phase = if is_loading {
        GamePhase::Loading
    } else if is_decided {
        GamePhase::Ended
    } else {
        GamePhase::Playing
    };
    LiveState::Game(LiveGame {
        phase,
        is_replay: game.is_replay,
        display_time: game.display_time,
        players,
        me,
    })
}

/// By name; failing that, the only human (a game against the AI).
fn find_me(players: &[LivePlayer], my_names: &[String]) -> Option<usize> {
    let by_name = players.iter().position(|player| {
        player.is_human
            && my_names
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&player.name))
    });
    by_name.or_else(|| {
        let mut humans = players
            .iter()
            .enumerate()
            .filter(|(_, player)| player.is_human);
        match (humans.next(), humans.next()) {
            (Some((index, _)), None) => Some(index),
            _ => None,
        }
    })
}

#[cfg(test)]
mod tests;
