//! Polls the SC2 Client API on its own thread and tells the UI through the
//! `live-changed` event whenever what it sees changes.

use crate::accounts::SharedFolders;
use crate::cues::{Announcer, CUE_SETTINGS_CHANGED_EVENT, CueControl, LoadedBuild};
use crate::live_record::BuildRecorder;
use crate::locks::lock_recovering;
use crate::obs::ObsLink;
use crate::opponents::{OpponentRow, opponent_row};
use crate::overlay::Overlay;
use crate::stream::StreamCard;
use sc2_live::{ClientApi, GamePhase, LiveError, LiveGame, LiveState};
use sc2_model::ToonHandle;
use sc2_store::{LiveBuild, Store};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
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
        /// Who the 1v1 opponent's name matched in the opponent database, looked up when the
        /// game appeared. Several players can share a name; empty if never played.
        known_opponents: Vec<OpponentRow>,
        /// The build the cues follow, so the pages show the same one.
        build_id: Option<String>,
        /// It was drawn by build order roulette for this game.
        is_drawn_build: bool,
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

pub struct LiveSetup {
    pub database: PathBuf,
    /// The included profiles; read when needed, as the accounts setting can change them.
    pub owners: SharedFolders,
    pub cues: Arc<CueControl>,
    pub builds_dir: PathBuf,
    pub overlay: Arc<Overlay>,
    pub obs: Arc<ObsLink>,
    pub stream: Arc<StreamCard>,
}

pub fn start(app: &AppHandle, setup: LiveSetup) -> SharedLiveView {
    let shared = Arc::new(Mutex::new(LiveView::Offline));
    let poller = Poller {
        app: app.clone(),
        shared: Arc::clone(&shared),
        setup,
    };
    std::thread::spawn(move || poller.run());
    shared
}

struct Poller {
    app: AppHandle,
    shared: SharedLiveView,
    setup: LiveSetup,
}

/// What the poller keeps between polls, on its own thread.
struct PollSession {
    api: ClientApi,
    announcer: Announcer,
    store: Option<Store>,
    my_names: Vec<String>,
    known_opponents: Vec<OpponentRow>,
    recorder: BuildRecorder,
    was_in_game: bool,
}

impl Poller {
    fn run(self) {
        let store = match Store::open(&self.setup.database) {
            Ok(store) => Some(store),
            Err(error) => {
                eprintln!("live mode cannot read the library: {error}");
                None
            }
        };
        let mut session = PollSession {
            api: ClientApi::default(),
            announcer: Announcer::new(Arc::clone(&self.setup.cues), self.setup.builds_dir.clone()),
            store,
            my_names: Vec::new(),
            known_opponents: Vec::new(),
            recorder: BuildRecorder::default(),
            was_in_game: false,
        };
        loop {
            let view = self.poll_once(&mut session);
            self.setup
                .stream
                .observe_live(&view, session.announcer.build());
            self.publish(view);
            std::thread::sleep(POLL_INTERVAL);
        }
    }

    /// One poll: reads the game, speaks what is due, records the build and returns what to show.
    fn poll_once(&self, session: &mut PollSession) -> LiveView {
        let state = self.poll_game(session);
        let game = match &state {
            Ok(LiveState::Game(game)) => Some(game),
            _ => None,
        };
        let store = session.store.as_ref();
        if session.announcer.tick() {
            self.notify_cue_settings();
        }
        match &state {
            Ok(LiveState::Game(game)) => session.announcer.on_game(game, store),
            Ok(_) => session.announcer.on_no_game(),
            // A failed poll mid-game is not a new game.
            Err(_) => {}
        }
        self.setup.overlay.set_in_game(game.is_some_and(is_played));
        self.setup.obs.observe(&state);
        let build_id = session.announcer.build_id();
        if let Some(record) = session.recorder.observe(game, build_id, now_unix()) {
            save_live_build(store, &record);
        }
        match state {
            Ok(state) => to_view(
                state,
                &session.known_opponents,
                session.announcer.loaded_build(),
            ),
            Err(error) => LiveView::Error {
                message: error.to_string(),
            },
        }
    }

    /// Polls the Client API. When a game appears, the own names and the opponent are looked up
    /// (reloading the names picks up newly imported games) and the game is read again with them.
    fn poll_game(&self, session: &mut PollSession) -> Result<LiveState, LiveError> {
        let mut state = session.api.poll(&session.my_names);
        let is_in_game = matches!(state, Ok(LiveState::Game(_)));
        if is_in_game && !session.was_in_game {
            let store = session.store.as_ref();
            session.my_names = self.load_my_names(store);
            state = session.api.poll(&session.my_names);
            session.known_opponents = match &state {
                Ok(LiveState::Game(game)) => self.look_up_opponent(store, game),
                _ => Vec::new(),
            };
        }
        session.was_in_game = is_in_game;
        state
    }

    fn owners(&self) -> Vec<ToonHandle> {
        let folders = lock_recovering(&self.setup.owners);
        folders.iter().map(|folder| folder.toon).collect()
    }

    fn load_my_names(&self, store: Option<&Store>) -> Vec<String> {
        let Some(store) = store else {
            return Vec::new();
        };
        let names = self
            .owners()
            .iter()
            .map(|owner| store.player_names(*owner))
            .collect::<Result<Vec<_>, _>>();
        match names {
            Ok(names) => names.into_iter().flatten().collect(),
            Err(error) => {
                eprintln!("could not read player names: {error}");
                Vec::new()
            }
        }
    }

    /// The 1v1 opponent's entries in the opponent database, by name, in the owners' regions.
    fn look_up_opponent(&self, store: Option<&Store>, game: &LiveGame) -> Vec<OpponentRow> {
        let (Some(store), Some(opponent)) = (store, game.opponent()) else {
            return Vec::new();
        };
        let regions: Vec<u8> = self.owners().iter().map(|owner| owner.region).collect();
        let found = crate::settings::game_modes(store)
            .and_then(|modes| store.opponents_named(&opponent.name, &regions, modes));
        match found {
            Ok(found) => found.into_iter().map(opponent_row).collect(),
            Err(error) => {
                eprintln!("could not look up the opponent: {error}");
                Vec::new()
            }
        }
    }

    fn notify_cue_settings(&self) {
        if let Err(error) = self
            .app
            .emit(CUE_SETTINGS_CHANGED_EVENT, self.setup.cues.settings())
        {
            eprintln!("failed to notify the UI: {error}");
        }
    }

    fn publish(&self, view: LiveView) {
        {
            let mut shared = lock_recovering(&self.shared);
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

/// A game being loaded or played, not a replay: when the overlay shows.
fn is_played(game: &LiveGame) -> bool {
    !game.is_replay && game.phase != GamePhase::Ended
}

fn save_live_build(store: Option<&Store>, record: &LiveBuild) {
    let Some(store) = store else {
        return;
    };
    if let Err(error) = store.record_live_build(record) {
        eprintln!("could not record the build of the live game: {error}");
    }
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

fn to_view(
    state: LiveState,
    known_opponents: &[OpponentRow],
    build: Option<LoadedBuild<'_>>,
) -> LiveView {
    match state {
        LiveState::Offline => LiveView::Offline,
        LiveState::Menus => LiveView::Menus,
        LiveState::Game(game) => game_view(game, known_opponents, build),
    }
}

fn game_view(
    game: LiveGame,
    known_opponents: &[OpponentRow],
    build: Option<LoadedBuild<'_>>,
) -> LiveView {
    LiveView::Game {
        build_id: build.as_ref().map(|build| build.id.to_owned()),
        is_drawn_build: build.is_some_and(|build| build.is_drawn),
        phase: match game.phase {
            GamePhase::Loading => "loading",
            GamePhase::Playing => "playing",
            GamePhase::Ended => "ended",
        },
        is_replay: game.is_replay,
        display_time: game.display_time,
        matchup: game.matchup(),
        known_opponents: known_opponents.to_vec(),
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
