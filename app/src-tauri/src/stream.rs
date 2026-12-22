//! The post-game card on stream: a small page on 127.0.0.1 that OBS (or any streaming app) adds as a
//! Browser Source. The main window draws the card as PNG and hands it over; this only stores it and
//! serves it for a set time. Off by default, and while off no server runs and no port is open.

use crate::export::PNG_SIGNATURE;
use crate::library::Library;
use crate::live::{LiveView, SharedLiveView};
use sc2_store::{Store, StoreResult};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::State;
use tiny_http::{Header, Method, Request, Response, Server};

const ENABLED_SETTING: &str = "stream.enabled";
const PORT_SETTING: &str = "stream.port";
const SECONDS_SETTING: &str = "stream.seconds";
const SHOW_OPPONENT_SETTING: &str = "stream.show_opponent";
const SHOW_MMR_SETTING: &str = "stream.show_mmr";
const SHOW_FIGURES_SETTING: &str = "stream.show_figures";
const SHOW_WENT_WELL_SETTING: &str = "stream.show_went_well";
const SHOW_COST_YOU_SETTING: &str = "stream.show_cost_you";
/// Near SC2's 6119 to be easy to remember, but not used by it.
const DEFAULT_PORT: u16 = 47119;
const MIN_PORT: u16 = 1024;
const DEFAULT_SECONDS: u32 = 20;
const MIN_SECONDS: u32 = 5;
const MAX_SECONDS: u32 = 120;
const LOCAL_ADDRESS: &str = "127.0.0.1";
const PAGE: &str = include_str!("stream_page.html");
/// A stopped server's listener closes on tiny_http's own thread a moment later, so a restart on the
/// same port retries for this long before calling it taken.
const PORT_RELEASE_WAIT: Duration = Duration::from_secs(1);
const PORT_RETRY_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamSettings {
    pub is_enabled: bool,
    pub port: u16,
    /// How long a card shows.
    pub seconds: u32,
    pub shows_opponent: bool,
    pub shows_mmr: bool,
    pub shows_figures: bool,
    pub shows_went_well: bool,
    pub shows_cost_you: bool,
}

impl Default for StreamSettings {
    fn default() -> Self {
        Self {
            is_enabled: false,
            port: DEFAULT_PORT,
            seconds: DEFAULT_SECONDS,
            shows_opponent: true,
            shows_mmr: true,
            shows_figures: true,
            shows_went_well: true,
            shows_cost_you: true,
        }
    }
}

impl StreamSettings {
    /// Missing or unreadable values fall back to the defaults.
    fn from_values(read: impl Fn(&str) -> Option<String>) -> Self {
        let defaults = Self::default();
        let flag = |key, default| read(key).map_or(default, |value| value == "true");
        Self {
            is_enabled: flag(ENABLED_SETTING, defaults.is_enabled),
            port: read(PORT_SETTING)
                .and_then(|value| value.parse().ok())
                .filter(|port| *port >= MIN_PORT)
                .unwrap_or(defaults.port),
            seconds: read(SECONDS_SETTING)
                .and_then(|value| value.parse().ok())
                .filter(|seconds| (MIN_SECONDS..=MAX_SECONDS).contains(seconds))
                .unwrap_or(defaults.seconds),
            shows_opponent: flag(SHOW_OPPONENT_SETTING, defaults.shows_opponent),
            shows_mmr: flag(SHOW_MMR_SETTING, defaults.shows_mmr),
            shows_figures: flag(SHOW_FIGURES_SETTING, defaults.shows_figures),
            shows_went_well: flag(SHOW_WENT_WELL_SETTING, defaults.shows_went_well),
            shows_cost_you: flag(SHOW_COST_YOU_SETTING, defaults.shows_cost_you),
        }
    }

    fn to_values(&self) -> [(&'static str, String); 8] {
        let flag = |value: bool| value.to_string();
        [
            (ENABLED_SETTING, flag(self.is_enabled)),
            (PORT_SETTING, self.port.to_string()),
            (SECONDS_SETTING, self.seconds.to_string()),
            (SHOW_OPPONENT_SETTING, flag(self.shows_opponent)),
            (SHOW_MMR_SETTING, flag(self.shows_mmr)),
            (SHOW_FIGURES_SETTING, flag(self.shows_figures)),
            (SHOW_WENT_WELL_SETTING, flag(self.shows_went_well)),
            (SHOW_COST_YOU_SETTING, flag(self.shows_cost_you)),
        ]
    }

    fn validate(&self) -> Result<(), String> {
        if self.port < MIN_PORT {
            return Err(format!("the port must be {MIN_PORT}–{}", u16::MAX));
        }
        if !(MIN_SECONDS..=MAX_SECONDS).contains(&self.seconds) {
            return Err(format!(
                "a card shows for {MIN_SECONDS}–{MAX_SECONDS} seconds"
            ));
        }
        Ok(())
    }

    fn load(store: &Store) -> StoreResult<Self> {
        let mut values = Vec::new();
        for (key, _) in Self::default().to_values() {
            values.push((key, store.setting(key)?));
        }
        Ok(Self::from_values(|key| {
            values
                .iter()
                .find(|(stored_key, _)| *stored_key == key)
                .and_then(|(_, value)| value.clone())
        }))
    }

    fn save(&self, store: &Store) -> StoreResult<()> {
        self.to_values()
            .iter()
            .try_for_each(|(key, value)| store.set_setting(key, value))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamStatus {
    pub settings: StreamSettings,
    /// The page OBS loads, while the server runs.
    pub address: Option<String>,
    /// Why the server isn't running although the card is on (e.g. the port is taken at start).
    pub problem: Option<String>,
}

/// The card the page shows. Each new card gets the next sequence number, so the page can tell a
/// new card from the one it already shows.
#[derive(Debug, Default)]
struct CardSlot {
    png: Option<Arc<[u8]>>,
    sequence: u64,
    shown_until: Option<Instant>,
}

impl CardSlot {
    fn show(&mut self, png: Vec<u8>, duration: Duration, now: Instant) {
        self.png = Some(png.into());
        self.sequence += 1;
        self.shown_until = Some(now + duration);
    }

    /// Zero once the time has run out, so a reloaded page never brings back an old card.
    fn remaining(&self, now: Instant) -> Duration {
        self.shown_until
            .map_or(Duration::ZERO, |until| until.saturating_duration_since(now))
    }

    fn state_json(&self, now: Instant) -> String {
        format!(
            r#"{{"sequence":{},"remainingMs":{}}}"#,
            self.sequence,
            self.remaining(now).as_millis()
        )
    }
}

type SharedCard = Arc<Mutex<CardSlot>>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The HTTP server on its own thread. Dropping the last `Server` closes the port.
struct RunningServer {
    port: u16,
    server: Arc<Server>,
    is_stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl RunningServer {
    /// `wait_for_port`: how long to retry while the port is still held, e.g. by a server just stopped.
    fn start(port: u16, card: SharedCard, wait_for_port: Duration) -> Result<Self, String> {
        let server = bind(port, wait_for_port).map(Arc::new)?;
        // The bound port, which differs when asked for 0 (any free port).
        let port = server
            .server_addr()
            .to_ip()
            .map_or(port, |address| address.port());
        let is_stopping = Arc::new(AtomicBool::new(false));
        let thread = {
            let server = Arc::clone(&server);
            let is_stopping = Arc::clone(&is_stopping);
            std::thread::Builder::new()
                .name("stream-card".to_owned())
                .spawn(move || serve(&server, port, &card, &is_stopping))
                .map_err(|error| format!("could not start the stream card server: {error}"))?
        };
        Ok(Self {
            port,
            server,
            is_stopping,
            thread: Some(thread),
        })
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        self.is_stopping.store(true, Ordering::Relaxed);
        self.server.unblock();
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            eprintln!("the stream card server stopped with a panic");
        }
    }
}

fn bind(port: u16, wait_for_port: Duration) -> Result<Server, String> {
    let deadline = Instant::now() + wait_for_port;
    loop {
        match Server::http((LOCAL_ADDRESS, port)) {
            Ok(server) => return Ok(server),
            Err(_) if Instant::now() < deadline => std::thread::sleep(PORT_RETRY_INTERVAL),
            Err(error) => return Err(format!("could not open port {port}: {error}")),
        }
    }
}

fn serve(server: &Server, port: u16, card: &SharedCard, is_stopping: &AtomicBool) {
    loop {
        match server.recv() {
            Ok(request) => respond(request, port, card),
            Err(_) if is_stopping.load(Ordering::Relaxed) => return,
            Err(error) => eprintln!("stream card server: {error}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    Page,
    State,
    Card,
    NotFound,
    MethodNotAllowed,
    /// Another site reaching 127.0.0.1 through its own name (DNS rebinding).
    Forbidden,
}

fn route(method: &Method, url: &str, host: Option<&str>, port: u16) -> Route {
    if !host.is_some_and(|host| is_own_host(host, port)) {
        return Route::Forbidden;
    }
    if *method != Method::Get {
        return Route::MethodNotAllowed;
    }
    // The page adds "?s=N" to the card so OBS never shows a cached one.
    let path = url.split_once('?').map_or(url, |(path, _)| path);
    match path {
        "/" => Route::Page,
        "/state" => Route::State,
        "/card.png" => Route::Card,
        _ => Route::NotFound,
    }
}

fn is_own_host(host: &str, port: u16) -> bool {
    let host = host.to_ascii_lowercase();
    host == format!("{LOCAL_ADDRESS}:{port}") || host == format!("localhost:{port}")
}

fn respond(request: Request, port: u16, card: &SharedCard) {
    let host = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Host"))
        .map(|header| header.value.as_str().to_owned());
    let route = route(request.method(), request.url(), host.as_deref(), port);
    let (status, content_type, body): (u16, &str, Vec<u8>) = match route {
        Route::Page => (200, "text/html; charset=utf-8", PAGE.into()),
        Route::State => {
            let json = lock(card).state_json(Instant::now());
            (200, "application/json", json.into_bytes())
        }
        Route::Card => match lock(card).png.clone() {
            Some(png) => (200, "image/png", png.to_vec()),
            None => (404, "text/plain", b"no card yet".to_vec()),
        },
        Route::NotFound => (404, "text/plain", b"not found".to_vec()),
        Route::MethodNotAllowed => (405, "text/plain", b"only GET".to_vec()),
        Route::Forbidden => (403, "text/plain", b"forbidden".to_vec()),
    };
    let response = Response::from_data(body)
        .with_status_code(status)
        .with_header(header("Content-Type", content_type))
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("X-Content-Type-Options", "nosniff"));
    if let Err(error) = request.respond(response) {
        eprintln!("stream card server could not answer: {error}");
    }
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("fixed headers are valid")
}

struct StreamState {
    settings: StreamSettings,
    server: Option<RunningServer>,
    problem: Option<String>,
}

/// Tauri state: the settings, the server while it runs, and the card it serves.
pub struct StreamCard {
    state: Mutex<StreamState>,
    card: SharedCard,
}

impl StreamCard {
    /// Starts the server when the card was left on. A taken port leaves it off for this run,
    /// with the reason shown in Settings; the saved choice stays on.
    pub fn start(store: &Store) -> StoreResult<Self> {
        let settings = StreamSettings::load(store)?;
        let card = SharedCard::default();
        let (server, problem) = if settings.is_enabled {
            match RunningServer::start(settings.port, Arc::clone(&card), Duration::ZERO) {
                Ok(server) => (Some(server), None),
                Err(error) => (None, Some(error)),
            }
        } else {
            (None, None)
        };
        Ok(Self {
            state: Mutex::new(StreamState {
                settings,
                server,
                problem,
            }),
            card,
        })
    }

    fn status(&self) -> StreamStatus {
        let state = lock(&self.state);
        StreamStatus {
            settings: state.settings.clone(),
            address: state
                .server
                .as_ref()
                .map(|server| format!("http://{LOCAL_ADDRESS}:{}/", server.port)),
            problem: state.problem.clone(),
        }
    }

    /// Starts, stops or moves the server to match `settings`. On a failure the card is left off.
    fn apply(&self, settings: StreamSettings) -> Result<(), String> {
        let mut state = lock(&self.state);
        let running_port = state.server.as_ref().map(|server| server.port);
        let wanted_port = settings.is_enabled.then_some(settings.port);
        state.settings = settings;
        state.problem = None;
        if running_port == wanted_port {
            return Ok(());
        }
        // Stopped first, so moving to another port never holds two.
        let wait_for_port = if state.server.take().is_some() {
            PORT_RELEASE_WAIT
        } else {
            Duration::ZERO
        };
        let Some(port) = wanted_port else {
            return Ok(());
        };
        match RunningServer::start(port, Arc::clone(&self.card), wait_for_port) {
            Ok(server) => {
                state.server = Some(server);
                Ok(())
            }
            Err(error) => {
                state.settings.is_enabled = false;
                Err(error)
            }
        }
    }

    /// Whether the card was taken: not while the feature is off.
    fn show(&self, png: Vec<u8>) -> bool {
        let state = lock(&self.state);
        if state.server.is_none() {
            return false;
        }
        let duration = Duration::from_secs(u64::from(state.settings.seconds));
        lock(&self.card).show(png, duration, Instant::now());
        true
    }
}

/// While a game loads or is played the stream shows the game, not the last one's card.
fn is_game_under_way(view: &LiveView) -> bool {
    matches!(view, LiveView::Game { phase, .. } if *phase != "ended")
}

#[tauri::command]
pub fn stream_status(stream: State<'_, Arc<StreamCard>>) -> StreamStatus {
    stream.status()
}

/// Saves the settings and starts or stops the server to match. When the port can't be opened, the
/// card is saved as off and the error returned.
#[tauri::command]
pub fn set_stream_settings(
    library: State<'_, Library>,
    stream: State<'_, Arc<StreamCard>>,
    settings: StreamSettings,
) -> Result<StreamStatus, String> {
    settings.validate()?;
    let applied = stream.apply(settings);
    let saved = stream.status().settings;
    {
        let store = library.store.lock().map_err(|error| error.to_string())?;
        saved.save(&store).map_err(|error| error.to_string())?;
    }
    applied.map(|()| stream.status())
}

/// Shows a card on stream. Outside a test, not while a game is loading or being played. Returns
/// whether it was shown.
#[tauri::command]
pub fn show_stream_card(
    stream: State<'_, Arc<StreamCard>>,
    live: State<'_, SharedLiveView>,
    png: Vec<u8>,
    is_test: bool,
) -> Result<bool, String> {
    if !png.starts_with(PNG_SIGNATURE) {
        return Err("the stream card is not a PNG image".to_owned());
    }
    let is_busy = live
        .lock()
        .map(|view| is_game_under_way(&view))
        .map_err(|error| error.to_string())?;
    if is_busy && !is_test {
        return Ok(false);
    }
    Ok(stream.show(png))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const PORT: u16 = 47119;
    const HOST: &str = "127.0.0.1:47119";

    #[test]
    fn settings_round_trip_and_bad_values_fall_back() {
        let changed = StreamSettings {
            is_enabled: true,
            port: 50000,
            seconds: 30,
            shows_mmr: false,
            ..StreamSettings::default()
        };
        let stored: HashMap<_, _> = changed.to_values().into_iter().collect();
        assert_eq!(
            StreamSettings::from_values(|key| stored.get(key).cloned()),
            changed
        );
        let bad: HashMap<_, _> = [(PORT_SETTING, "80"), (SECONDS_SETTING, "600")]
            .into_iter()
            .map(|(key, value)| (key, value.to_owned()))
            .collect();
        assert_eq!(
            StreamSettings::from_values(|key| bad.get(key).cloned()),
            StreamSettings::default()
        );
    }

    #[test]
    fn validate_rejects_low_ports_and_odd_times() {
        let with = |port, seconds| StreamSettings {
            port,
            seconds,
            ..StreamSettings::default()
        };
        assert!(with(1024, 5).validate().is_ok());
        assert!(with(1023, 20).validate().is_err());
        assert!(with(PORT, 4).validate().is_err());
        assert!(with(PORT, 121).validate().is_err());
    }

    #[test]
    fn a_card_shows_for_its_time_and_a_new_one_replaces_it() {
        let now = Instant::now();
        let mut slot = CardSlot::default();
        assert_eq!(slot.state_json(now), r#"{"sequence":0,"remainingMs":0}"#);
        slot.show(vec![1], Duration::from_secs(20), now);
        assert_eq!(
            slot.state_json(now + Duration::from_secs(5)),
            r#"{"sequence":1,"remainingMs":15000}"#
        );
        assert_eq!(
            slot.remaining(now + Duration::from_secs(25)),
            Duration::ZERO
        );
        slot.show(
            vec![2],
            Duration::from_secs(20),
            now + Duration::from_secs(30),
        );
        assert_eq!(slot.sequence, 2);
        assert_eq!(slot.png.as_deref(), Some(&[2][..]));
    }

    #[test]
    fn routes_only_get_from_the_own_host() {
        let get = |url, host| route(&Method::Get, url, host, PORT);
        assert_eq!(get("/", Some(HOST)), Route::Page);
        assert_eq!(get("/state", Some("LOCALHOST:47119")), Route::State);
        assert_eq!(get("/card.png?s=3", Some(HOST)), Route::Card);
        assert_eq!(get("/other", Some(HOST)), Route::NotFound);
        assert_eq!(get("/", Some("evil.example:47119")), Route::Forbidden);
        assert_eq!(get("/", Some("127.0.0.1:1234")), Route::Forbidden);
        assert_eq!(get("/", None), Route::Forbidden);
        assert_eq!(
            route(&Method::Post, "/", Some(HOST), PORT),
            Route::MethodNotAllowed
        );
    }

    #[test]
    fn a_taken_port_is_an_error_and_a_stopped_server_frees_its_port() {
        let card = SharedCard::default();
        let first = RunningServer::start(0, Arc::clone(&card), Duration::ZERO)
            .expect("port 0 picks a free port");
        let port = first
            .server
            .server_addr()
            .to_ip()
            .expect("listens on an IP address")
            .port();
        assert!(RunningServer::start(port, Arc::clone(&card), Duration::ZERO).is_err());
        drop(first);
        assert!(RunningServer::start(port, card, PORT_RELEASE_WAIT).is_ok());
    }

    /// The status line and body of one raw HTTP/1.0 request.
    fn fetch(port: u16, request: &str) -> (String, Vec<u8>) {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect((LOCAL_ADDRESS, port)).expect("connects");
        stream.write_all(request.as_bytes()).expect("sends");
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).expect("reads");
        let head_end = bytes
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .map_or(bytes.len(), |index| index + 4);
        let head = String::from_utf8_lossy(&bytes[..head_end]);
        let status = head.lines().next().unwrap_or_default().to_owned();
        (status, bytes[head_end..].to_vec())
    }

    #[test]
    fn serves_the_page_and_state_and_refuses_other_hosts_and_methods() {
        let card = SharedCard::default();
        lock(&card).show(
            PNG_SIGNATURE.to_vec(),
            Duration::from_secs(20),
            Instant::now(),
        );
        let server = RunningServer::start(0, card, Duration::ZERO).expect("starts");
        let port = server.server.server_addr().to_ip().expect("IP").port();
        let get = |path: &str, host: &str| {
            fetch(
                port,
                &format!("GET {path} HTTP/1.0\r\nHost: {host}\r\n\r\n"),
            )
        };
        let own = format!("127.0.0.1:{port}");
        let text = |(status, body): (String, Vec<u8>)| {
            (status, String::from_utf8_lossy(&body).into_owned())
        };
        let (status, body) = text(get("/", &own));
        assert!(status.contains("200"), "{status}");
        assert!(body.contains("/card.png?s="));
        let (status, body) = text(get("/state", &own));
        assert!(status.contains("200"), "{status}");
        assert!(
            body.starts_with(r#"{"sequence":1,"remainingMs":"#),
            "{body}"
        );
        let (status, body) = get("/card.png?s=1", &format!("localhost:{port}"));
        assert!(status.contains("200") && body.starts_with(PNG_SIGNATURE));
        assert!(get("/", "evil.example").0.contains("403"));
        let post = format!("POST /state HTTP/1.0\r\nHost: {own}\r\nContent-Length: 0\r\n\r\n");
        assert!(fetch(port, &post).0.contains("405"));
    }

    #[test]
    fn only_loading_and_playing_count_as_a_game_under_way() {
        let game = |phase| LiveView::Game {
            phase,
            is_replay: false,
            display_time: 0.0,
            players: Vec::new(),
            me: None,
            matchup: None,
            known_opponents: Vec::new(),
            build_id: None,
            is_drawn_build: false,
        };
        assert!(is_game_under_way(&game("loading")));
        assert!(is_game_under_way(&game("playing")));
        assert!(!is_game_under_way(&game("ended")));
        assert!(!is_game_under_way(&LiveView::Menus));
    }
}
