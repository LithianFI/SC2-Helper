//! The OBS connection, on its own thread so a slow or closed OBS never holds up the live poll.
//! It connects when needed, keeps the connection while it works, and retries a switch or a
//! recording start/stop that couldn't be made until OBS answers.

use super::recording::{GameEnd, RecordingChange};
use crate::live::now_unix;
use crate::locks::lock_recovering;
use sc2_obs::{
    ObsClient, ObsEndpoint, ObsError, ObsResult, STATUS_OUTPUT_NOT_RUNNING, STATUS_OUTPUT_RUNNING,
};
use sc2_store::{Recording, Store};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How often a switch or recording change that failed because OBS wasn't there is tried again.
const RETRY_INTERVAL: Duration = Duration::from_secs(5);

pub enum Job {
    /// Connect to this OBS from now on; `None` disconnects.
    Endpoint(Option<ObsEndpoint>),
    Scene(String),
    Recording(RecordingChange),
}

/// Recording as asked for by the game, and as it stands in OBS.
#[derive(Debug, Default)]
struct RecordingState {
    is_wanted: bool,
    /// The game the recording is of, once it ended.
    game_end: Option<GameEnd>,
    /// When the recording this app started began; `None` when it didn't start one.
    started_at_unix: Option<i64>,
    /// OBS was already recording when this game began (e.g. the whole session): that recording
    /// is the streamer's, so this game gets none of its own and theirs is never stopped.
    is_declined: bool,
}

/// What Settings shows about the connection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionStatus {
    pub is_connected: bool,
    /// The last thing that went wrong, until something works again.
    pub problem: Option<String>,
}

pub type SharedConnection = Arc<Mutex<ConnectionStatus>>;

pub struct Worker {
    endpoint: Option<ObsEndpoint>,
    client: Option<ObsClient>,
    /// The latest scene asked for that OBS hasn't taken yet.
    pending_scene: Option<String>,
    recording: RecordingState,
    /// Where finished recordings are noted; opened when the first one is.
    database: PathBuf,
    store: Option<Store>,
    status: SharedConnection,
}

impl Worker {
    pub fn new(status: SharedConnection, database: PathBuf) -> Self {
        Self {
            endpoint: None,
            client: None,
            pending_scene: None,
            recording: RecordingState::default(),
            database,
            store: None,
            status,
        }
    }

    pub fn run(mut self, jobs: Receiver<Job>) {
        loop {
            match jobs.recv_timeout(RETRY_INTERVAL) {
                Ok(job) => self.take(job),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if self.endpoint.is_some() {
                self.apply_pending_scene();
                self.apply_recording();
            }
        }
    }

    fn take(&mut self, job: Job) {
        match job {
            Job::Endpoint(endpoint) => {
                self.client = None;
                self.pending_scene = None;
                self.endpoint = endpoint;
                if self.endpoint.is_none() {
                    self.recording = RecordingState::default();
                }
                if self.endpoint.is_some() {
                    // Connect now, so Settings shows at once whether it works.
                    let connected = self.with_client(|_| Ok(()));
                    self.report(connected);
                } else {
                    *lock_recovering(&self.status) = ConnectionStatus::default();
                }
            }
            Job::Scene(scene) => self.pending_scene = Some(scene),
            Job::Recording(RecordingChange::Start) => {
                self.recording.is_wanted = true;
                self.recording.is_declined = false;
                self.recording.game_end = None;
            }
            Job::Recording(RecordingChange::Stop(game_end)) => {
                self.recording.is_wanted = false;
                self.recording.game_end = game_end;
            }
        }
    }

    fn apply_recording(&mut self) {
        if self.recording.is_wanted {
            self.start_recording();
        } else {
            self.stop_own_recording();
        }
    }

    fn start_recording(&mut self) {
        if self.recording.started_at_unix.is_some() || self.recording.is_declined {
            return;
        }
        let result = self.with_client(ObsClient::start_recording);
        match &result {
            Ok(()) => self.recording.started_at_unix = Some(now_unix()),
            Err(error) if error.is_refusal(STATUS_OUTPUT_RUNNING) => {
                self.recording.is_declined = true;
                return self.report(Ok(()));
            }
            Err(error) if !error.is_fatal() => self.recording.is_declined = true,
            Err(_) => {}
        }
        self.report(result);
    }

    fn stop_own_recording(&mut self) {
        let Some(started_at_unix) = self.recording.started_at_unix else {
            return;
        };
        let result = self.with_client(ObsClient::stop_recording);
        match &result {
            Ok(path) => {
                self.recording.started_at_unix = None;
                if let Some(game_end) = self.recording.game_end.take() {
                    self.save_recording(path, started_at_unix, game_end);
                }
            }
            // Stopped by hand: nothing to stop, and OBS didn't say where it went.
            Err(error) if error.is_refusal(STATUS_OUTPUT_NOT_RUNNING) => {
                self.recording.started_at_unix = None;
                return self.report(Ok(String::new()));
            }
            Err(error) if !error.is_fatal() => self.recording.started_at_unix = None,
            Err(_) => {}
        }
        self.report(result);
    }

    fn save_recording(&mut self, path: &str, started_at_unix: i64, game_end: GameEnd) {
        let recording = Recording {
            path: path.to_owned(),
            started_at_unix,
            ended_at_unix: game_end.ended_at_unix,
            duration_seconds: game_end.duration_seconds,
        };
        if self.store.is_none() {
            self.store = Store::open(&self.database)
                .map_err(|error| eprintln!("could not open the library for recordings: {error}"))
                .ok();
        }
        let saved = self
            .store
            .as_ref()
            .map(|store| store.record_recording(&recording));
        if let Some(Err(error)) = saved {
            eprintln!("could not note the game's recording: {error}");
        }
    }

    fn apply_pending_scene(&mut self) {
        let Some(scene) = self.pending_scene.clone() else {
            return;
        };
        let result = self.with_client(|client| client.set_program_scene(&scene));
        // A refusal (e.g. no scene by that name) won't change by retrying.
        if result.as_ref().is_ok() || result.as_ref().is_err_and(|error| !error.is_fatal()) {
            self.pending_scene = None;
        }
        self.report(result);
    }

    /// Runs `request` on the open connection, or on a new one when there is none or it dropped.
    fn with_client<T>(
        &mut self,
        mut request: impl FnMut(&mut ObsClient) -> ObsResult<T>,
    ) -> ObsResult<T> {
        if let Some(client) = self.client.as_mut() {
            match request(client) {
                Err(error) if error.is_fatal() => self.client = None,
                done => return done,
            }
        }
        let endpoint = self
            .endpoint
            .as_ref()
            .ok_or_else(|| ObsError::Unreachable("OBS is off in Settings".to_owned()))?;
        let mut client = ObsClient::connect(endpoint)?;
        let result = request(&mut client);
        if !result.as_ref().is_err_and(ObsError::is_fatal) {
            self.client = Some(client);
        }
        result
    }

    fn report<T>(&self, result: ObsResult<T>) {
        let mut status = lock_recovering(&self.status);
        match result {
            Ok(_) => {
                *status = ConnectionStatus {
                    is_connected: true,
                    problem: None,
                }
            }
            Err(error) => {
                status.is_connected = self.client.is_some();
                status.problem = Some(error.to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_obs::fake::{FAKE_RECORDING, FakeObs};

    /// A library file of its own for each test, removed afterwards.
    struct TempDatabase(PathBuf);

    impl TempDatabase {
        fn new(name: &str) -> Self {
            let file = format!("sc2-helper-obs-{}-{name}.sqlite", std::process::id());
            Self(std::env::temp_dir().join(file))
        }
    }

    impl Drop for TempDatabase {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let mut path = self.0.clone().into_os_string();
                path.push(suffix);
                let _ = std::fs::remove_file(path);
            }
        }
    }

    const GAME_END: GameEnd = GameEnd {
        ended_at_unix: 5_000,
        duration_seconds: 600.0,
    };

    fn worker_for(obs: &FakeObs, database: &TempDatabase) -> Worker {
        let mut worker = Worker::new(SharedConnection::default(), database.0.clone());
        worker.take(Job::Endpoint(Some(obs.endpoint(""))));
        worker
    }

    /// As the run loop does: take the job, then act on it.
    fn feed(worker: &mut Worker, job: Job) {
        worker.take(job);
        worker.apply_pending_scene();
        worker.apply_recording();
    }

    #[test]
    fn records_a_game_and_notes_where_it_went() {
        let obs = FakeObs::start(None);
        let database = TempDatabase::new("records");
        let mut worker = worker_for(&obs, &database);
        feed(&mut worker, Job::Recording(RecordingChange::Start));
        assert!(obs.is_recording());
        feed(
            &mut worker,
            Job::Recording(RecordingChange::Stop(Some(GAME_END))),
        );
        assert!(!obs.is_recording());
        assert_eq!(obs.request_types(), ["StartRecord", "StopRecord"]);
        let store = Store::open(&database.0).unwrap();
        assert_eq!(
            store.recording_near(5_010, 598.0).unwrap().as_deref(),
            Some(FAKE_RECORDING)
        );
        assert_eq!(lock_recovering(&worker.status).problem, None);
    }

    #[test]
    fn never_stops_a_recording_the_streamer_started() {
        let obs = FakeObs::start(None);
        let database = TempDatabase::new("declined");
        let mut worker = worker_for(&obs, &database);
        obs.set_recording(true);
        feed(&mut worker, Job::Recording(RecordingChange::Start));
        feed(
            &mut worker,
            Job::Recording(RecordingChange::Stop(Some(GAME_END))),
        );
        assert!(obs.is_recording());
        assert_eq!(obs.request_types(), ["StartRecord"]);
        assert_eq!(lock_recovering(&worker.status).problem, None);
    }

    #[test]
    fn a_recording_stopped_by_hand_is_no_problem() {
        let obs = FakeObs::start(None);
        let database = TempDatabase::new("by-hand");
        let mut worker = worker_for(&obs, &database);
        feed(&mut worker, Job::Recording(RecordingChange::Start));
        obs.set_recording(false);
        feed(
            &mut worker,
            Job::Recording(RecordingChange::Stop(Some(GAME_END))),
        );
        assert_eq!(worker.recording.started_at_unix, None);
        assert_eq!(lock_recovering(&worker.status).problem, None);
        // Nothing to note, and the library was never even opened.
        assert!(worker.store.is_none());
    }

    #[test]
    fn switches_scenes_and_reports_a_missing_one() {
        let obs = FakeObs::start(None);
        let database = TempDatabase::new("scenes");
        let mut worker = worker_for(&obs, &database);
        assert!(lock_recovering(&worker.status).is_connected);
        feed(&mut worker, Job::Scene("Game".to_owned()));
        assert_eq!(obs.requests()[0]["requestData"]["sceneName"], "Game");
        feed(&mut worker, Job::Scene("Gone".to_owned()));
        // Refused: not retried, but shown.
        assert_eq!(worker.pending_scene, None);
        assert!(lock_recovering(&worker.status).problem.is_some());
    }

    #[test]
    fn a_closed_obs_keeps_the_switch_for_later() {
        let unreachable = ObsEndpoint {
            host: "127.0.0.1".to_owned(),
            port: std::net::TcpListener::bind("127.0.0.1:0")
                .and_then(|listener| listener.local_addr())
                .unwrap()
                .port(),
            password: String::new(),
        };
        let database = TempDatabase::new("closed");
        let mut worker = Worker::new(SharedConnection::default(), database.0.clone());
        feed(&mut worker, Job::Endpoint(Some(unreachable)));
        feed(&mut worker, Job::Scene("Game".to_owned()));
        assert_eq!(worker.pending_scene.as_deref(), Some("Game"));
        assert!(!lock_recovering(&worker.status).is_connected);
    }
}
