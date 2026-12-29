//! OBS, through its built-in websocket server: scene switching (the out-of-game, loading or
//! in-game scene as SC2's state changes) and recording each game. Both off by default; while both
//! are off nothing connects.

mod recording;
mod scenes;
mod worker;

use crate::library::Library;
use crate::live::now_unix;
use crate::locks::lock_recovering;
use crate::setting_values::{flag_text, is_flag_on};
use recording::{RecordingChange, RecordingTracker};
use sc2_live::{LiveError, LiveState};
use sc2_obs::{ObsClient, ObsEndpoint};
use sc2_store::{Store, StoreResult};
use scenes::{Moment, SceneChoice, SceneSwitcher};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::State;
use worker::{ConnectionStatus, Job, SharedConnection, Worker};

const ENABLED_SETTING: &str = "obs.enabled";
const HOST_SETTING: &str = "obs.host";
const PORT_SETTING: &str = "obs.port";
/// Stored as typed, like every setting; it never leaves this PC but for OBS's login hash.
const PASSWORD_SETTING: &str = "obs.password";
const OUT_OF_GAME_SCENE_SETTING: &str = "obs.out_of_game_scene";
const IN_GAME_SCENE_SETTING: &str = "obs.in_game_scene";
const LOADING_SCENE_SETTING: &str = "obs.loading_scene";
const HOLD_SECONDS_SETTING: &str = "obs.hold_seconds";
const REPLAYS_SETTING: &str = "obs.switches_for_replays";
const RECORDS_GAMES_SETTING: &str = "obs.records_games";
/// What OBS records to; anything else in the recordings table is never opened.
const VIDEO_EXTENSIONS: [&str; 6] = ["mkv", "mp4", "mov", "flv", "ts", "m3u8"];
const DEFAULT_HOST: &str = "127.0.0.1";
/// obs-websocket's default.
const DEFAULT_PORT: u16 = 4455;
/// Long enough to see "Victory" or "Defeat" before the scene changes.
const DEFAULT_HOLD_SECONDS: u32 = 3;
const MAX_HOLD_SECONDS: u32 = 60;
/// A host name's longest form (RFC 1035).
const MAX_HOST_LENGTH: usize = 253;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObsSettings {
    /// Scene switching is on.
    pub is_enabled: bool,
    pub host: String,
    pub port: u16,
    pub password: String,
    /// Empty: don't switch for that moment.
    pub out_of_game_scene: String,
    pub in_game_scene: String,
    /// Empty: the in-game scene.
    pub loading_scene: String,
    pub hold_seconds: u32,
    pub switches_for_replays: bool,
    /// Record each played game, from its loading screen until the hold after it ends.
    pub records_games: bool,
}

/// Leaves the password out, should settings ever be logged.
impl fmt::Debug for ObsSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ObsSettings")
            .field("is_enabled", &self.is_enabled)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("has_password", &!self.password.is_empty())
            .field("out_of_game_scene", &self.out_of_game_scene)
            .field("in_game_scene", &self.in_game_scene)
            .field("loading_scene", &self.loading_scene)
            .field("hold_seconds", &self.hold_seconds)
            .field("switches_for_replays", &self.switches_for_replays)
            .field("records_games", &self.records_games)
            .finish()
    }
}

impl Default for ObsSettings {
    fn default() -> Self {
        Self {
            is_enabled: false,
            host: DEFAULT_HOST.to_owned(),
            port: DEFAULT_PORT,
            password: String::new(),
            out_of_game_scene: String::new(),
            in_game_scene: String::new(),
            loading_scene: String::new(),
            hold_seconds: DEFAULT_HOLD_SECONDS,
            switches_for_replays: false,
            records_games: false,
        }
    }
}

impl ObsSettings {
    /// Missing or unreadable values fall back to the defaults.
    fn from_values(read: impl Fn(&str) -> Option<String>) -> Self {
        let defaults = Self::default();
        let flag = |key, default| read(key).map_or(default, |value| is_flag_on(Some(&value)));
        let text = |key, default: String| read(key).unwrap_or(default);
        Self {
            is_enabled: flag(ENABLED_SETTING, defaults.is_enabled),
            host: read(HOST_SETTING)
                .filter(|host| is_valid_host(host))
                .unwrap_or(defaults.host),
            port: read(PORT_SETTING)
                .and_then(|value| value.parse().ok())
                .filter(|port| *port > 0)
                .unwrap_or(defaults.port),
            password: text(PASSWORD_SETTING, defaults.password),
            out_of_game_scene: text(OUT_OF_GAME_SCENE_SETTING, defaults.out_of_game_scene),
            in_game_scene: text(IN_GAME_SCENE_SETTING, defaults.in_game_scene),
            loading_scene: text(LOADING_SCENE_SETTING, defaults.loading_scene),
            hold_seconds: read(HOLD_SECONDS_SETTING)
                .and_then(|value| value.parse().ok())
                .filter(|seconds| *seconds <= MAX_HOLD_SECONDS)
                .unwrap_or(defaults.hold_seconds),
            switches_for_replays: flag(REPLAYS_SETTING, defaults.switches_for_replays),
            records_games: flag(RECORDS_GAMES_SETTING, defaults.records_games),
        }
    }

    fn to_values(&self) -> [(&'static str, String); 10] {
        let flag = |value: bool| flag_text(value).to_owned();
        [
            (ENABLED_SETTING, flag(self.is_enabled)),
            (HOST_SETTING, self.host.clone()),
            (PORT_SETTING, self.port.to_string()),
            (PASSWORD_SETTING, self.password.clone()),
            (OUT_OF_GAME_SCENE_SETTING, self.out_of_game_scene.clone()),
            (IN_GAME_SCENE_SETTING, self.in_game_scene.clone()),
            (LOADING_SCENE_SETTING, self.loading_scene.clone()),
            (HOLD_SECONDS_SETTING, self.hold_seconds.to_string()),
            (REPLAYS_SETTING, flag(self.switches_for_replays)),
            (RECORDS_GAMES_SETTING, flag(self.records_games)),
        ]
    }

    fn validate(&self) -> Result<(), String> {
        if !is_valid_host(&self.host) {
            return Err("enter OBS's address, e.g. 127.0.0.1".to_owned());
        }
        if self.port == 0 {
            return Err("the port must be 1–65535".to_owned());
        }
        if self.hold_seconds > MAX_HOLD_SECONDS {
            return Err(format!(
                "the game stays on for 0–{MAX_HOLD_SECONDS} seconds"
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

    fn endpoint(&self) -> ObsEndpoint {
        ObsEndpoint {
            host: self.host.trim().to_owned(),
            port: self.port,
            password: self.password.clone(),
        }
    }

    /// Where the worker connects: nowhere while switching and recording are both off.
    fn wanted_endpoint(&self) -> Option<ObsEndpoint> {
        (self.is_enabled || self.records_games).then(|| self.endpoint())
    }

    fn scene_choice(&self) -> SceneChoice {
        SceneChoice {
            out_of_game: self.out_of_game_scene.clone(),
            in_game: self.in_game_scene.clone(),
            loading: self.loading_scene.clone(),
            hold: Duration::from_secs(u64::from(self.hold_seconds)),
        }
    }
}

fn is_valid_host(host: &str) -> bool {
    let host = host.trim();
    !host.is_empty() && host.len() <= MAX_HOST_LENGTH && !host.contains(char::is_whitespace)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObsStatus {
    pub settings: ObsSettings,
    pub connection: ConnectionStatus,
}

/// Tauri state, also handed to the live poller.
pub struct ObsLink {
    settings: Mutex<ObsSettings>,
    switcher: Mutex<SceneSwitcher>,
    recorder: Mutex<RecordingTracker>,
    jobs: Sender<Job>,
    connection: SharedConnection,
}

impl ObsLink {
    /// `database`: where the worker notes finished recordings.
    pub fn start(store: &Store, database: PathBuf) -> StoreResult<Arc<Self>> {
        let settings = ObsSettings::load(store)?;
        let connection = SharedConnection::default();
        let (jobs, received) = channel();
        let worker = Worker::new(Arc::clone(&connection), database);
        std::thread::spawn(move || worker.run(received));
        let link = Arc::new(Self {
            jobs,
            connection,
            switcher: Mutex::new(SceneSwitcher::default()),
            recorder: Mutex::new(RecordingTracker::default()),
            settings: Mutex::new(settings),
        });
        let endpoint = lock_recovering(&link.settings).wanted_endpoint();
        link.send(Job::Endpoint(endpoint));
        Ok(link)
    }

    /// Called on every live poll; switches the scene or starts/stops recording when SC2's
    /// state asks for it.
    pub fn observe(&self, state: &Result<LiveState, LiveError>) {
        let settings = lock_recovering(&self.settings).clone();
        let now = Instant::now();
        if settings.is_enabled {
            let moment = Moment::of(state, settings.switches_for_replays);
            let switch =
                lock_recovering(&self.switcher).observe(moment, &settings.scene_choice(), now);
            if let Some(scene) = switch {
                self.send(Job::Scene(scene));
            }
        }
        if settings.records_games {
            let hold = settings.scene_choice().hold;
            let change = lock_recovering(&self.recorder).observe(state, hold, now, now_unix());
            if let Some(change) = change {
                self.send(Job::Recording(change));
            }
        }
    }

    fn apply(&self, settings: ObsSettings) {
        let mut current = lock_recovering(&self.settings);
        // Turned off mid-game: stop the recording this app started, before any disconnect.
        if current.records_games && !settings.records_games {
            self.send(Job::Recording(RecordingChange::Stop(None)));
        }
        if current.wanted_endpoint() != settings.wanted_endpoint() {
            self.send(Job::Endpoint(settings.wanted_endpoint()));
        }
        // Start afresh: changed settings are no reason to act until SC2's state moves.
        *lock_recovering(&self.switcher) = SceneSwitcher::default();
        if current.records_games != settings.records_games {
            *lock_recovering(&self.recorder) = RecordingTracker::default();
        }
        *current = settings;
    }

    fn status(&self) -> ObsStatus {
        ObsStatus {
            settings: lock_recovering(&self.settings).clone(),
            connection: lock_recovering(&self.connection).clone(),
        }
    }

    fn send(&self, job: Job) {
        if self.jobs.send(job).is_err() {
            eprintln!("the OBS connection thread has stopped");
        }
    }
}

#[tauri::command]
pub fn obs_status(obs: State<'_, Arc<ObsLink>>) -> ObsStatus {
    obs.status()
}

#[tauri::command]
pub fn set_obs_settings(
    library: State<'_, Library>,
    obs: State<'_, Arc<ObsLink>>,
    settings: ObsSettings,
) -> Result<ObsStatus, String> {
    settings.validate()?;
    {
        let store = library.store()?;
        settings.save(&store).map_err(|error| error.to_string())?;
    }
    obs.apply(settings);
    Ok(obs.status())
}

/// "Test connection": connects with these settings (saved or not) and lists OBS's scenes.
#[tauri::command]
pub async fn obs_scene_names(settings: ObsSettings) -> Result<Vec<String>, String> {
    settings.validate()?;
    let endpoint = settings.endpoint();
    tauri::async_runtime::spawn_blocking(move || {
        ObsClient::connect(&endpoint).and_then(|mut client| client.scene_names())
    })
    .await
    .map_err(|error| format!("the OBS check stopped: {error}"))?
    .map_err(|error| error.to_string())
}

/// The recording of the game that ended then and lasted that long, if its file is still there.
fn find_recording(
    store: &Store,
    ended_at_unix: i64,
    duration_seconds: f64,
) -> Result<Option<PathBuf>, String> {
    let path = store
        .recording_near(ended_at_unix, duration_seconds)
        .map_err(|error| error.to_string())?;
    Ok(path
        .map(PathBuf::from)
        .filter(|path| is_video(path) && path.is_file()))
}

fn is_video(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            VIDEO_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

/// The file name of a game's recording, for the game page; `None` if there is none.
#[tauri::command]
pub fn game_recording(
    library: State<'_, Library>,
    ended_at_unix: i64,
    duration_seconds: f64,
) -> Result<Option<String>, String> {
    let store = library.store()?;
    let path = find_recording(&store, ended_at_unix, duration_seconds)?;
    Ok(path.map(|path| {
        path.file_name()
            .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy())
            .into_owned()
    }))
}

/// Opens a game's recording in the system's video player. Looked up again here, so only a file
/// OBS made for this app is ever opened.
#[tauri::command]
pub fn open_game_recording(
    library: State<'_, Library>,
    ended_at_unix: i64,
    duration_seconds: f64,
) -> Result<(), String> {
    let path = {
        let store = library.store()?;
        find_recording(&store, ended_at_unix, duration_seconds)?
    };
    let path = path.ok_or_else(|| "the recording is no longer there".to_owned())?;
    open_with_system(&path)
}

/// Not through a shell: the path is one argument.
fn open_with_system(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let program = "xdg-open";
    let mut child = std::process::Command::new(program)
        .arg(path)
        .spawn()
        .map_err(|error| format!("could not open the recording: {error}"))?;
    // Reaped on the side, so no finished opener lingers.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn settings_round_trip_and_bad_values_fall_back() {
        let changed = ObsSettings {
            is_enabled: true,
            host: "192.168.1.20".to_owned(),
            port: 4460,
            password: "secret".to_owned(),
            out_of_game_scene: "Just chatting".to_owned(),
            in_game_scene: "SC2".to_owned(),
            loading_scene: "Hidden".to_owned(),
            hold_seconds: 10,
            switches_for_replays: true,
            records_games: true,
        };
        let stored: HashMap<_, _> = changed.to_values().into_iter().collect();
        assert_eq!(
            ObsSettings::from_values(|key| stored.get(key).cloned()),
            changed
        );
        let bad: HashMap<_, _> = [
            (HOST_SETTING, " "),
            (PORT_SETTING, "0"),
            (HOLD_SECONDS_SETTING, "61"),
        ]
        .into_iter()
        .map(|(key, value)| (key, value.to_owned()))
        .collect();
        assert_eq!(
            ObsSettings::from_values(|key| bad.get(key).cloned()),
            ObsSettings::default()
        );
    }

    #[test]
    fn off_by_default_and_never_logs_the_password() {
        let settings = ObsSettings {
            password: "hunter2".to_owned(),
            ..ObsSettings::default()
        };
        assert!(!settings.is_enabled && !settings.records_games);
        assert_eq!(settings.wanted_endpoint(), None);
        let recording_only = ObsSettings {
            records_games: true,
            ..ObsSettings::default()
        };
        assert!(recording_only.wanted_endpoint().is_some());
        assert!(!format!("{settings:?}").contains("hunter2"));
    }

    #[test]
    fn validate_rejects_blank_hosts_and_long_holds() {
        let with = |host: &str, hold_seconds| ObsSettings {
            host: host.to_owned(),
            hold_seconds,
            ..ObsSettings::default()
        };
        assert!(with("localhost", 0).validate().is_ok());
        assert!(with("", 3).validate().is_err());
        assert!(with("my pc", 3).validate().is_err());
        assert!(with("localhost", 61).validate().is_err());
    }

    #[test]
    fn only_video_files_are_opened() {
        assert!(is_video(Path::new("/videos/2026-12-29 20-15-00.mkv")));
        assert!(is_video(Path::new("C:\\Videos\\game.MP4")));
        assert!(!is_video(Path::new("/tmp/evil.sh")));
        assert!(!is_video(Path::new("/videos/no-extension")));
    }
}
