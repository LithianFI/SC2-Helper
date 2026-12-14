//! Spoken build-order cues: settings shared with the UI, and the announcer the live
//! poller drives once per poll.

use crate::builds::selected_build;
use crate::library::Library;
use sc2_live::{
    BuildOrder, CueTracker, GamePhase, LiveGame, Reminder, load_general_reminders,
    reminder_schedule,
};
use sc2_store::Store;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::State;
use tts::Tts;

const MUTED_SETTING: &str = "cue.muted";
const LEAD_SETTING: &str = "cue.lead_seconds";
const DEFAULT_LEAD_SECONDS: f64 = 5.0;
const MAX_LEAD_SECONDS: f64 = 30.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CueSettings {
    pub is_muted: bool,
    /// How long before a step's time it is spoken.
    pub lead_seconds: f64,
    /// Why speech is unavailable, if it is.
    pub speech_error: Option<String>,
}

/// Shared between commands and the live poller.
pub struct CueControl {
    settings: Mutex<CueSettings>,
    /// Bumped whenever the build files are re-read or a build is picked, so the
    /// announcer reloads its build.
    builds_revision: AtomicU64,
}

impl CueControl {
    pub fn load(store: &Store) -> sc2_store::StoreResult<Self> {
        let is_muted = store
            .setting(MUTED_SETTING)?
            .is_some_and(|value| value == "true");
        let lead_seconds = store
            .setting(LEAD_SETTING)?
            .and_then(|value| value.parse().ok())
            .unwrap_or(DEFAULT_LEAD_SECONDS);
        Ok(Self {
            settings: Mutex::new(CueSettings {
                is_muted,
                lead_seconds,
                speech_error: None,
            }),
            builds_revision: AtomicU64::new(0),
        })
    }

    pub fn settings(&self) -> CueSettings {
        self.settings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn update(&self, change: impl FnOnce(&mut CueSettings)) {
        change(
            &mut self
                .settings
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
    }

    pub fn builds_changed(&self) {
        self.builds_revision.fetch_add(1, Ordering::Relaxed);
    }

    fn builds_revision(&self) -> u64 {
        self.builds_revision.load(Ordering::Relaxed)
    }
}

#[tauri::command]
pub fn cue_settings(control: State<'_, Arc<CueControl>>) -> CueSettings {
    control.settings()
}

#[tauri::command]
pub fn set_cue_settings(
    control: State<'_, Arc<CueControl>>,
    library: State<'_, Library>,
    is_muted: bool,
    lead_seconds: f64,
) -> Result<CueSettings, String> {
    if !(0.0..=MAX_LEAD_SECONDS).contains(&lead_seconds) {
        return Err(format!("lead time must be 0–{MAX_LEAD_SECONDS} seconds"));
    }
    {
        let store = library.store.lock().map_err(|error| error.to_string())?;
        store
            .set_setting(MUTED_SETTING, if is_muted { "true" } else { "false" })
            .and_then(|()| store.set_setting(LEAD_SETTING, &lead_seconds.to_string()))
            .map_err(|error| error.to_string())?;
    }
    control.update(|settings| {
        settings.is_muted = is_muted;
        settings.lead_seconds = lead_seconds;
    });
    Ok(control.settings())
}

/// Lives on the poller thread; speech handles are not shared across threads.
pub struct Announcer {
    control: Arc<CueControl>,
    builds_dir: PathBuf,
    speech: Option<Tts>,
    tracker: CueTracker,
    build: Option<BuildOrder>,
    /// When the build's steps are due, for `tracker`.
    step_times: Vec<f64>,
    /// The build's and the general reminders, as (time, what to say), sorted by time.
    reminders: Vec<(f64, String)>,
    reminder_times: Vec<f64>,
    reminder_tracker: CueTracker,
    /// The matchup (none in team games) and builds revision the cues were loaded for.
    loaded_for: Option<(Option<String>, u64)>,
}

impl Announcer {
    pub fn new(control: Arc<CueControl>, builds_dir: PathBuf) -> Self {
        let speech = match Tts::default() {
            Ok(speech) => Some(speech),
            Err(error) => {
                control.update(|settings| {
                    settings.speech_error = Some(format!("speech unavailable: {error}"));
                });
                None
            }
        };
        Self {
            control,
            builds_dir,
            speech,
            tracker: CueTracker::default(),
            build: None,
            step_times: Vec::new(),
            reminders: Vec::new(),
            reminder_times: Vec::new(),
            reminder_tracker: CueTracker::default(),
            loaded_for: None,
        }
    }

    /// Speaks the steps and reminders that are due. Called once per poll while a game is on screen.
    pub fn on_game(&mut self, game: &LiveGame, store: Option<&Store>) {
        if game.phase != GamePhase::Playing {
            return;
        }
        self.reload_if_changed(game.matchup(), store);
        let settings = self.control.settings();
        // Advance even when muted, so unmuting does not read out what was missed.
        let due_steps =
            self.tracker
                .due(&self.step_times, game.display_time, settings.lead_seconds);
        // Reminders come at their time: they say when to look, not what to start.
        let due_reminders = self
            .reminder_tracker
            .due(&self.reminder_times, game.display_time, 0.0);
        if settings.is_muted {
            return;
        }
        let steps = self.build.as_ref().map_or(&[][..], |build| &build.steps);
        let texts = due_steps
            .into_iter()
            .map(|index| steps[index].say.as_deref().unwrap_or(&steps[index].text))
            .chain(
                due_reminders
                    .into_iter()
                    .map(|index| self.reminders[index].1.as_str()),
            );
        let Some(speech) = &mut self.speech else {
            return;
        };
        for text in texts {
            if let Err(error) = speech.speak(text, false) {
                eprintln!("speaking {text:?} failed: {error}");
            }
        }
    }

    /// The build loaded for the game on screen, if any.
    pub fn build_id(&self) -> Option<&str> {
        self.build.as_ref().map(|build| build.id.as_str())
    }

    fn reload_if_changed(&mut self, matchup: Option<String>, store: Option<&Store>) {
        let key = (matchup, self.control.builds_revision());
        if self.loaded_for.as_ref() == Some(&key) {
            return;
        }
        self.build = key.0.as_deref().and_then(|matchup| {
            store.and_then(|store| selected_build(&self.builds_dir, store, matchup))
        });
        self.step_times = self.build.as_ref().map_or_else(Vec::new, |build| {
            build.steps.iter().map(|step| step.at_seconds).collect()
        });
        let general = load_general_reminders(&self.builds_dir).unwrap_or_else(|error| {
            eprintln!("could not read the general reminders: {error}");
            Vec::new()
        });
        let build_reminders = self
            .build
            .as_ref()
            .map_or(&[][..], |build| &build.reminders);
        self.reminders = spoken_schedule(build_reminders.iter().chain(&general).cloned().collect());
        self.reminder_times = self.reminders.iter().map(|(time, _)| *time).collect();
        // The trackers' stale-cue rule keeps a mid-game switch from reading out a backlog.
        self.tracker = CueTracker::default();
        self.reminder_tracker = CueTracker::default();
        self.loaded_for = Some(key);
    }
}

/// Every time a reminder is due, with what to say then, sorted by time.
fn spoken_schedule(reminders: Vec<Reminder>) -> Vec<(f64, String)> {
    reminder_schedule(&reminders)
        .into_iter()
        .map(|(time, index)| (time, reminders[index].spoken().to_owned()))
        .collect()
}
