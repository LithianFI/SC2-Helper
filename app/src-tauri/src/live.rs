//! Polls the SC2 Client API on its own thread and tells the UI through the
//! `live-changed` event whenever what it sees changes.

use sc2_live::{ClientApi, GamePhase, LiveGame, LiveState};
use sc2_model::ToonHandle;
use sc2_store::Store;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub const LIVE_CHANGED_EVENT: &str = "live-changed";
/// The Client API has no events; once a second keeps the clock current without load.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum LiveView {
    Offline,
    Menus,
    Game {
        /// "loading", "playing" or "ended".
        phase: &'static str,
        is_replay: bool,
        display_time: f64,
        players: Vec<LivePlayerView>,
        me: Option<usize>,
        matchup: Option<String>,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePlayerView {
    pub name: String,
    pub race: &'static str,
    pub is_human: bool,
}

/// Shared with commands so a newly opened page can ask for the current state.
pub type SharedLiveView = Arc<Mutex<LiveView>>;

pub fn start(app: &AppHandle, database: PathBuf, owners: Vec<ToonHandle>) -> SharedLiveView {
    let shared = Arc::new(Mutex::new(LiveView::Offline));
    let poller = Poller {
        app: app.clone(),
        shared: Arc::clone(&shared),
        database,
        owners,
    };
    std::thread::spawn(move || poller.run());
    shared
}

struct Poller {
    app: AppHandle,
    shared: SharedLiveView,
    database: PathBuf,
    owners: Vec<ToonHandle>,
}

impl Poller {
    fn run(self) {
        let api = ClientApi::default();
        let mut my_names = Vec::new();
        let mut was_in_game = false;
        loop {
            // Names only matter when a game appears; reloading then picks up newly imported games.
            let mut state = api.poll(&my_names);
            let is_in_game = matches!(state, Ok(LiveState::Game(_)));
            if is_in_game && !was_in_game {
                my_names = self.load_my_names();
                state = api.poll(&my_names);
            }
            let view = match state {
                Ok(state) => to_view(state),
                Err(error) => LiveView::Error {
                    message: error.to_string(),
                },
            };
            was_in_game = is_in_game;
            self.publish(view);
            std::thread::sleep(POLL_INTERVAL);
        }
    }

    fn load_my_names(&self) -> Vec<String> {
        let names = Store::open(&self.database).and_then(|store| {
            self.owners
                .iter()
                .map(|owner| store.player_names(*owner))
                .collect::<Result<Vec<_>, _>>()
        });
        match names {
            Ok(names) => names.into_iter().flatten().collect(),
            Err(error) => {
                eprintln!("could not read player names: {error}");
                Vec::new()
            }
        }
    }

    fn publish(&self, view: LiveView) {
        {
            let mut shared = self
                .shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if *shared == view {
                return;
            }
            *shared = view.clone();
        }
        if let Err(error) = self.app.emit(LIVE_CHANGED_EVENT, view) {
            eprintln!("failed to notify the UI: {error}");
        }
    }
}

fn to_view(state: LiveState) -> LiveView {
    match state {
        LiveState::Offline => LiveView::Offline,
        LiveState::Menus => LiveView::Menus,
        LiveState::Game(game) => game_view(game),
    }
}

fn game_view(game: LiveGame) -> LiveView {
    LiveView::Game {
        phase: match game.phase {
            GamePhase::Loading => "loading",
            GamePhase::Playing => "playing",
            GamePhase::Ended => "ended",
        },
        is_replay: game.is_replay,
        display_time: game.display_time,
        matchup: game.matchup(),
        me: game.me,
        players: game
            .players
            .into_iter()
            .map(|player| LivePlayerView {
                name: player.name,
                race: player.race.name(),
                is_human: player.is_human,
            })
            .collect(),
    }
}
