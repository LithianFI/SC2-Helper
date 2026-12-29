//! Spoken build-order cues: settings shared with the UI, and the announcer the live
//! poller drives once per poll.

use crate::build_choice::{read_live_build_options, roulette_build, selected_build};
use crate::library::Library;
use crate::locks::lock_recovering;
use crate::setting_values::{flag_text, read_flag};
use crate::speech::{Speech, VoiceOption};
use sc2_live::{
    BuildOrder, CUE_MERGE_SECONDS, CueTracker, GamePhase, LiveGame, Reminder, joined_phrase,
    load_general_reminders, reminder_schedule, spoken_text,
};
use sc2_store::Store;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::State;

/// Sent with the new `CueSettings` when the poller changes them (the voice note).
pub const CUE_SETTINGS_CHANGED_EVENT: &str = "cue-settings-changed";
const MUTED_SETTING: &str = "cue.muted";
const LEAD_SETTING: &str = "cue.lead_seconds";
/// A voice id; empty means the system default.
const VOICE_SETTING: &str = "cue.voice";
/// What "Test" says: short, and like a real cue.
const TEST_PHRASE: &str = "Gateway, then Cybernetics Core";
const DEFAULT_LEAD_SECONDS: f64 = 5.0;
const MAX_LEAD_SECONDS: f64 = 30.0;
/// The clock going back more than this means another game (or a replay rewound).
const CLOCK_RESET_SECONDS: f64 = 2.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CueSettings {
    pub is_muted: bool,
    /// How long before a step's time it is spoken.
    pub lead_seconds: f64,
    /// Why speech is unavailable, if it is.
    pub speech_error: Option<String>,
    /// The chosen voice's id; none is the system default.
    pub voice: Option<String>,
    /// The installed voices, listed when speech starts.
    pub voices: Vec<VoiceOption>,
    /// Why the chosen voice isn't speaking, if it isn't.
    pub voice_note: Option<String>,
}

/// Shared between commands and the live poller.
pub struct CueControl {
    settings: Mutex<CueSettings>,
    /// Bumped whenever the build files are re-read or a build is picked, so the
    /// announcer reloads its build.
    builds_revision: AtomicU64,
    /// "Test" was pressed: the announcer speaks a sample on its next poll.
    is_test_requested: AtomicBool,
}

impl CueControl {
    pub fn load(store: &Store) -> sc2_store::StoreResult<Self> {
        let is_muted = read_flag(store, MUTED_SETTING)?;
        let lead_seconds = store
            .setting(LEAD_SETTING)?
            .and_then(|value| value.parse().ok())
            .unwrap_or(DEFAULT_LEAD_SECONDS);
        let voice = store
            .setting(VOICE_SETTING)?
            .filter(|value| !value.is_empty());
        Ok(Self {
            settings: Mutex::new(CueSettings {
                is_muted,
                lead_seconds,
                speech_error: None,
                voice,
                voices: Vec::new(),
                voice_note: None,
            }),
            builds_revision: AtomicU64::new(0),
            is_test_requested: AtomicBool::new(false),
        })
    }

    pub fn settings(&self) -> CueSettings {
        lock_recovering(&self.settings).clone()
    }

    fn update(&self, change: impl FnOnce(&mut CueSettings)) {
        change(&mut lock_recovering(&self.settings));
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
        let store = library.store()?;
        store
            .set_setting(MUTED_SETTING, flag_text(is_muted))
            .and_then(|()| store.set_setting(LEAD_SETTING, &lead_seconds.to_string()))
            .map_err(|error| error.to_string())?;
    }
    control.update(|settings| {
        settings.is_muted = is_muted;
        settings.lead_seconds = lead_seconds;
    });
    Ok(control.settings())
}

/// Saves the voice; the announcer switches to it on its next poll.
#[tauri::command]
pub fn set_cue_voice(
    control: State<'_, Arc<CueControl>>,
    library: State<'_, Library>,
    voice: Option<String>,
) -> Result<CueSettings, String> {
    let voice = voice.filter(|id| !id.is_empty());
    {
        let store = library.store()?;
        store
            .set_setting(VOICE_SETTING, voice.as_deref().unwrap_or(""))
            .map_err(|error| error.to_string())?;
    }
    control.update(|settings| settings.voice = voice);
    Ok(control.settings())
}

/// Speaks a sample in the chosen voice within a poll (about a second), even when muted.
#[tauri::command]
pub fn test_cue_voice(control: State<'_, Arc<CueControl>>) {
    control.is_test_requested.store(true, Ordering::Relaxed);
}

/// Lives on the poller thread; speech handles are not shared across threads.
pub struct Announcer {
    control: Arc<CueControl>,
    builds_dir: PathBuf,
    speech: Option<Speech>,
    tracker: CueTracker,
    build: Option<BuildOrder>,
    /// The build's spoken steps, as (time, what to say), sorted by time; silent ones left out.
    spoken_steps: Vec<(f64, String)>,
    /// When the spoken steps are due, for `tracker`.
    step_times: Vec<f64>,
    /// The build's and the general reminders, as (time, what to say), sorted by time.
    reminders: Vec<(f64, String)>,
    reminder_times: Vec<f64>,
    reminder_tracker: CueTracker,
    /// What the cues were loaded for.
    loaded_for: Option<LoadKey>,
    games: GameCounter,
    /// The roulette build drawn for this game, kept when the builds are re-read.
    drawn_id: Option<String>,
    /// The roulette build of the game before, not to be drawn twice in a row.
    previous_drawn_id: Option<String>,
}

/// Counts games, so each new one loads (and maybe draws) its build afresh. A game is new after
/// the Client API showed no game, or when the clock goes back.
#[derive(Debug)]
struct GameCounter {
    number: u64,
    is_between_games: bool,
    last_clock: f64,
}

impl Default for GameCounter {
    fn default() -> Self {
        Self {
            number: 0,
            is_between_games: true,
            last_clock: 0.0,
        }
    }
}

impl GameCounter {
    fn on_no_game(&mut self) {
        self.is_between_games = true;
    }

    /// Notes a poll's clock; true if it belongs to a new game.
    fn is_new_game(&mut self, clock: f64) -> bool {
        let is_new = self.is_between_games || clock + CLOCK_RESET_SECONDS < self.last_clock;
        if is_new {
            self.number += 1;
            self.is_between_games = false;
        }
        self.last_clock = clock;
        is_new
    }
}

/// The matchup (none in team games), builds revision and game the cues were loaded for.
type LoadKey = (Option<String>, u64, u64);

/// The build loaded for the game on screen.
pub struct LoadedBuild<'a> {
    pub id: &'a str,
    /// Drawn by build order roulette, for this game only.
    pub is_drawn: bool,
}

impl Announcer {
    pub fn new(control: Arc<CueControl>, builds_dir: PathBuf) -> Self {
        let speech = match Speech::start() {
            Ok(speech) => {
                let voices = speech.voice_options();
                control.update(|settings| settings.voices = voices);
                Some(speech)
            }
            Err(error) => {
                control.update(|settings| settings.speech_error = Some(error));
                None
            }
        };
        Self {
            control,
            builds_dir,
            speech,
            tracker: CueTracker::default(),
            build: None,
            spoken_steps: Vec::new(),
            step_times: Vec::new(),
            reminders: Vec::new(),
            reminder_times: Vec::new(),
            reminder_tracker: CueTracker::default(),
            loaded_for: None,
            games: GameCounter::default(),
            drawn_id: None,
            previous_drawn_id: None,
        }
    }

    /// Called on every poll: switches to a newly chosen voice and speaks a requested test.
    /// True when the settings changed (a voice was applied), so the UI can be told.
    pub fn tick(&mut self) -> bool {
        let Some(speech) = &mut self.speech else {
            return false;
        };
        let wanted = self.control.settings().voice;
        let note = speech.use_voice(wanted.as_deref());
        let is_voice_applied = note.is_some();
        if let Some(note) = note {
            self.control.update(|settings| settings.voice_note = note);
        }
        if self
            .control
            .is_test_requested
            .swap(false, Ordering::Relaxed)
        {
            speech.speak(TEST_PHRASE);
        }
        is_voice_applied
    }

    /// Called when the Client API reports no game (not on a failed poll), so the next is new.
    pub fn on_no_game(&mut self) {
        self.games.on_no_game();
    }

    fn note_clock(&mut self, clock: f64) {
        if self.games.is_new_game(clock) && self.drawn_id.is_some() {
            self.previous_drawn_id = self.drawn_id.take();
        }
    }

    /// Speaks the steps and reminders that are due. Called once per poll while a game is on screen.
    /// Loads the game's build from when it appears, so the loading screen shows it too.
    pub fn on_game(&mut self, game: &LiveGame, store: Option<&Store>) {
        self.note_clock(game.display_time);
        self.reload_if_changed(game, store);
        if game.phase != GamePhase::Playing {
            return;
        }
        let settings = self.control.settings();
        // Advance even when muted, so unmuting does not read out what was missed.
        let due_steps = self.tracker.due(
            &self.step_times,
            game.display_time,
            settings.lead_seconds,
            CUE_MERGE_SECONDS,
        );
        // Reminders come at their time: they say when to look, not what to start.
        let due_reminders =
            self.reminder_tracker
                .due(&self.reminder_times, game.display_time, 0.0, 0.0);
        if settings.is_muted {
            return;
        }
        let step_parts: Vec<String> = due_steps
            .into_iter()
            .map(|index| self.spoken_steps[index].1.clone())
            .collect();
        let step_phrase = (!step_parts.is_empty()).then(|| joined_phrase(&step_parts));
        let texts = step_phrase.into_iter().chain(
            due_reminders
                .into_iter()
                .map(|index| self.reminders[index].1.clone()),
        );
        let Some(speech) = &mut self.speech else {
            return;
        };
        for text in texts {
            speech.speak(&text);
        }
    }

    /// The build loaded for the game on screen, if any.
    pub fn build(&self) -> Option<&BuildOrder> {
        self.build.as_ref()
    }

    pub fn build_id(&self) -> Option<&str> {
        self.build.as_ref().map(|build| build.id.as_str())
    }

    pub fn loaded_build(&self) -> Option<LoadedBuild<'_>> {
        self.build.as_ref().map(|build| LoadedBuild {
            id: &build.id,
            is_drawn: self.drawn_id.as_deref() == Some(build.id.as_str()),
        })
    }

    fn reload_if_changed(&mut self, game: &LiveGame, store: Option<&Store>) {
        let key = (
            game.matchup(),
            self.control.builds_revision(),
            self.games.number,
        );
        if self.loaded_for.as_ref() == Some(&key) {
            return;
        }
        self.build = match (key.0.as_deref(), store) {
            (Some(matchup), Some(store)) => self.load_build(store, matchup, game.is_replay),
            _ => None,
        };
        self.spoken_steps = self.build.as_ref().map_or_else(Vec::new, spoken_steps);
        self.step_times = self.spoken_steps.iter().map(|(time, _)| *time).collect();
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

impl Announcer {
    /// The picked build, or with roulette on in a game being played, the one drawn for it (drawn
    /// once per game, and again only if its file is gone).
    fn load_build(&mut self, store: &Store, matchup: &str, is_replay: bool) -> Option<BuildOrder> {
        let options = read_live_build_options(store);
        let map = options.map.as_deref();
        if !options.is_roulette || is_replay {
            self.drawn_id = None;
            return selected_build(&self.builds_dir, store, matchup, map);
        }
        let kept = self.drawn_id.as_deref().and_then(|id| {
            let (builds, _) = sc2_live::load_builds(&self.builds_dir);
            builds
                .into_iter()
                .find(|build| build.id == id && build.matchup == matchup)
        });
        let build = kept.or_else(|| {
            roulette_build(
                &self.builds_dir,
                matchup,
                map,
                self.previous_drawn_id.as_deref(),
            )
        });
        self.drawn_id = build.as_ref().map(|build| build.id.clone());
        build
    }
}

/// The steps that are spoken (marked so, and not after `speak_until`), with what to say, in
/// the build's (time) order.
fn spoken_steps(build: &BuildOrder) -> Vec<(f64, String)> {
    build
        .steps
        .iter()
        .filter(|step| {
            step.speak
                && build
                    .speak_until_seconds
                    .is_none_or(|until| step.at_seconds <= until)
        })
        .map(|step| {
            (
                step.at_seconds,
                spoken_text(&step.text, step.say.as_deref()),
            )
        })
        .collect()
}

/// Every time a reminder is due, with what to say then, sorted by time.
fn spoken_schedule(reminders: Vec<Reminder>) -> Vec<(f64, String)> {
    reminder_schedule(&reminders)
        .into_iter()
        .map(|(time, index)| (time, reminders[index].spoken().to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_is_new_after_the_menus_or_when_the_clock_goes_back() {
        let mut games = GameCounter::default();
        let news: Vec<bool> = [0.0, 1.0, 300.0, 299.5]
            .into_iter()
            .map(|clock| games.is_new_game(clock))
            .collect();
        assert_eq!(news, [true, false, false, false]);
        // A rematch straight from the score screen, or a replay rewound.
        assert!(games.is_new_game(0.0));
        games.on_no_game();
        assert!(games.is_new_game(0.0));
        assert!(!games.is_new_game(1.0));
        assert_eq!(games.number, 3);
    }

    #[test]
    fn only_marked_steps_up_to_speak_until_are_spoken_in_short() {
        let step = |at_seconds: f64, text: &str, speak: bool| sc2_live::BuildOrderStep {
            at_seconds,
            text: text.to_owned(),
            say: None,
            unit: text.to_owned(),
            count: 1,
            supply: None,
            speak,
        };
        let build = BuildOrder {
            id: "PvZ/x.toml".to_owned(),
            matchup: "PvZ".to_owned(),
            name: "x".to_owned(),
            notes: None,
            maps: Vec::new(),
            speak_until_seconds: Some(120.0),
            steps: vec![
                step(20.0, "Pylon", false),
                step(98.0, "Cybernetics Core", true),
                step(120.0, "Gateway", true),
                step(140.0, "Twilight Council", true),
            ],
            reminders: Vec::new(),
        };
        assert_eq!(
            spoken_steps(&build),
            [(98.0, "Core".to_owned()), (120.0, "Gate".to_owned())]
        );
    }
}
