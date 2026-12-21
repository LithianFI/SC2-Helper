//! Build-order files for live mode: `<app data>/builds/<matchup>/*.toml`, read on every
//! request so edits show up without restarting. The chosen build per matchup is a store setting.

use crate::commands::{GameRef, default_player, load_game};
use crate::cues::CueControl;
use crate::detail::shown_player;
use crate::library::Library;
use sc2_analysis::{
    PlannedStep, StepCheck, check_build, known_names, start_evidence, started_items, supply_count,
};
use sc2_live::{
    BuildOrder, NewBuild, NewBuildStep, Reminder, delete_build as delete_build_file, is_matchup,
    load_builds, load_general_reminders, overwrite_build,
    save_general_reminders as save_general_reminders_file, save_new_build,
};
use sc2_store::{PlannedBuild, Store, StoreResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::State;

const BUILDS_FOLDER: &str = "builds";
const EXAMPLE_MATCHUP: &str = "PvZ";
const EXAMPLE_FILE: &str = "dt-prism-example.toml";
const EXAMPLE_BUILD: &str = include_str!("../builds/PvZ/dt-prism-example.toml");
const SELECTED_SETTING_PREFIX: &str = "build.";
/// The map chosen on the Live tab; empty for none.
const LIVE_MAP_SETTING: &str = "live.map";
const ROULETTE_SETTING: &str = "live.build_roulette";

pub struct BuildsFolder(pub PathBuf);

/// Creates the folder with an example build on first run only, so a deleted example stays deleted.
pub fn prepare(data_dir: &Path) -> std::io::Result<BuildsFolder> {
    let dir = data_dir.join(BUILDS_FOLDER);
    if !dir.exists() {
        let example_dir = dir.join(EXAMPLE_MATCHUP);
        std::fs::create_dir_all(&example_dir)?;
        std::fs::write(example_dir.join(EXAMPLE_FILE), EXAMPLE_BUILD)?;
    }
    Ok(BuildsFolder(dir))
}

fn selected_id(store: &Store, matchup: &str) -> StoreResult<Option<String>> {
    store.setting(&format!("{SELECTED_SETTING_PREFIX}{matchup}"))
}

/// What narrows the Live tab's builds: the map the user said they are on (the game can't tell),
/// and whether a random build is drawn each game.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveBuildOptions {
    pub map: Option<String>,
    pub is_roulette: bool,
}

fn load_live_build_options(store: &Store) -> StoreResult<LiveBuildOptions> {
    let map = store
        .setting(LIVE_MAP_SETTING)?
        .filter(|map| !map.is_empty());
    let is_roulette = store
        .setting(ROULETTE_SETTING)?
        .is_some_and(|value| value == "true");
    Ok(LiveBuildOptions { map, is_roulette })
}

pub fn read_live_build_options(store: &Store) -> LiveBuildOptions {
    load_live_build_options(store).unwrap_or_else(|error| {
        eprintln!("could not read the live build options: {error}");
        LiveBuildOptions::default()
    })
}

/// The matchup's builds for the map: those meant for it first, then those for any map. Without
/// a map, all of them. Mirrors `buildChoices` in `buildProgress.ts`.
pub fn build_choices(builds: Vec<BuildOrder>, matchup: &str, map: Option<&str>) -> Vec<BuildOrder> {
    let (mut for_map, any_map): (Vec<_>, Vec<_>) = builds
        .into_iter()
        .filter(|build| build.matchup == matchup)
        .filter(|build| {
            map.is_none_or(|map| build.maps.is_empty() || build.maps.iter().any(|m| m == map))
        })
        .partition(|build| !build.maps.is_empty() && map.is_some());
    for_map.extend(any_map);
    for_map
}

/// The build picked last for the matchup if it suits the chosen map, else the first that does;
/// `None` if none does.
pub fn selected_build(
    dir: &Path,
    store: &Store,
    matchup: &str,
    map: Option<&str>,
) -> Option<BuildOrder> {
    let (builds, _) = load_builds(dir);
    let mut choices = build_choices(builds, matchup, map);
    let picked = selected_id(store, matchup).unwrap_or_else(|error| {
        eprintln!("could not read the picked build: {error}");
        None
    });
    let index = picked
        .and_then(|id| choices.iter().position(|build| build.id == id))
        .unwrap_or(0);
    (index < choices.len()).then(|| choices.swap_remove(index))
}

/// A build drawn at random from the matchup's builds for the map, not `previous` again when
/// there is another; `None` if there are none.
pub fn roulette_build(
    dir: &Path,
    matchup: &str,
    map: Option<&str>,
    previous: Option<&str>,
) -> Option<BuildOrder> {
    let (builds, _) = load_builds(dir);
    let mut choices = build_choices(builds, matchup, map);
    let previous_index = previous.and_then(|id| choices.iter().position(|build| build.id == id));
    let index = roulette_index(choices.len(), previous_index, random_number())?;
    Some(choices.swap_remove(index))
}

/// An index below `count` from `random`, skipping `previous` when there is another choice.
fn roulette_index(count: usize, previous: Option<usize>, random: u64) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let Some(previous) = previous.filter(|_| count > 1) else {
        return Some((random % count as u64) as usize);
    };
    // Draw among the others, then step over the previous one.
    let index = (random % (count as u64 - 1)) as usize;
    Some(if index >= previous { index + 1 } else { index })
}

/// Good enough for picking a build: `RandomState` is seeded randomly, and the clock varies it.
fn random_number() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    hasher.write_u128(nanos);
    hasher.finish()
}

#[tauri::command]
pub fn live_build_options(library: State<'_, Library>) -> Result<LiveBuildOptions, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    load_live_build_options(&store).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn set_live_build_options(
    library: State<'_, Library>,
    cues: State<'_, Arc<CueControl>>,
    options: LiveBuildOptions,
) -> Result<(), String> {
    let map = options.map.as_deref().map(str::trim).unwrap_or("");
    let store = library.store.lock().map_err(|error| error.to_string())?;
    store
        .set_setting(LIVE_MAP_SETTING, map)
        .and_then(|()| {
            store.set_setting(
                ROULETTE_SETTING,
                if options.is_roulette { "true" } else { "false" },
            )
        })
        .map_err(|error| error.to_string())?;
    cues.builds_changed();
    Ok(())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildsView {
    pub folder: String,
    pub builds: Vec<BuildView>,
    pub errors: Vec<BuildFileErrorView>,
    /// Matchup → id of the build picked last for it.
    pub selected: HashMap<String, String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildView {
    pub id: String,
    pub matchup: String,
    pub name: String,
    pub notes: Option<String>,
    /// Empty means any map.
    pub maps: Vec<String>,
    pub steps: Vec<BuildStepView>,
    pub reminders: Vec<ReminderView>,
}

/// A reminder as the UI shows and edits it, in a build or the general list.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderView {
    pub at_seconds: f64,
    pub every_seconds: Option<u32>,
    pub until_seconds: Option<f64>,
    pub text: String,
    /// Empty or null: the text is spoken.
    pub say: Option<String>,
}

impl From<Reminder> for ReminderView {
    fn from(reminder: Reminder) -> Self {
        Self {
            at_seconds: reminder.at_seconds,
            every_seconds: reminder.every_seconds,
            until_seconds: reminder.until_seconds,
            text: reminder.text,
            say: reminder.say,
        }
    }
}

/// Checks the edited reminders and turns them into what the file holds.
fn reminders_from_views(views: Vec<ReminderView>) -> Result<Vec<Reminder>, String> {
    let mut reminders = Vec::with_capacity(views.len());
    for (index, view) in views.into_iter().enumerate() {
        let number = index + 1;
        let times = [Some(view.at_seconds), view.until_seconds];
        if times
            .into_iter()
            .flatten()
            .any(|time| !(0.0..=MAX_STEP_SECONDS).contains(&time))
        {
            return Err(format!("reminder {number}: the time is out of range"));
        }
        let say = view
            .say
            .as_deref()
            .map(str::trim)
            .filter(|say| !say.is_empty());
        let reminder = Reminder {
            at_seconds: view.at_seconds,
            every_seconds: view.every_seconds,
            until_seconds: view.until_seconds,
            text: view.text.trim().to_owned(),
            say: say.map(str::to_owned),
        };
        if let Some(problem) = reminder.problem() {
            return Err(format!("reminder {number}: {problem}"));
        }
        reminders.push(reminder);
    }
    reminders.sort_by(|a, b| a.at_seconds.total_cmp(&b.at_seconds));
    Ok(reminders)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildStepView {
    pub at_seconds: f64,
    pub text: String,
    pub say: Option<String>,
    /// What the step is checked against: the file's `unit`, else taken from the text.
    pub unit: String,
    pub count: u32,
    pub supply: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildFileErrorView {
    pub path: String,
    pub message: String,
}

fn build_view(build: BuildOrder) -> BuildView {
    BuildView {
        id: build.id,
        matchup: build.matchup,
        name: build.name,
        notes: build.notes,
        maps: build.maps,
        steps: build
            .steps
            .into_iter()
            .map(|step| BuildStepView {
                at_seconds: step.at_seconds,
                text: step.text,
                say: step.say,
                unit: step.unit,
                count: step.count,
                supply: step.supply,
            })
            .collect(),
        reminders: build
            .reminders
            .into_iter()
            .map(ReminderView::from)
            .collect(),
    }
}

#[tauri::command]
pub fn list_builds(
    folder: State<'_, BuildsFolder>,
    library: State<'_, Library>,
    cues: State<'_, Arc<CueControl>>,
) -> Result<BuildsView, String> {
    let (builds, errors) = load_builds(&folder.0);
    cues.builds_changed();
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let mut selected = HashMap::new();
    for build in &builds {
        if selected.contains_key(&build.matchup) {
            continue;
        }
        if let Some(id) = selected_id(&store, &build.matchup).map_err(|error| error.to_string())? {
            selected.insert(build.matchup.clone(), id);
        }
    }
    Ok(BuildsView {
        folder: folder.0.to_string_lossy().into_owned(),
        builds: builds.into_iter().map(build_view).collect(),
        errors: errors
            .into_iter()
            .map(|error| BuildFileErrorView {
                path: error.path.to_string_lossy().into_owned(),
                message: error.error.to_string(),
            })
            .collect(),
        selected,
    })
}

#[tauri::command]
pub fn select_build(
    library: State<'_, Library>,
    cues: State<'_, Arc<CueControl>>,
    matchup: String,
    id: String,
) -> Result<(), String> {
    if !is_matchup(&matchup) {
        return Err(format!("not a 1v1 matchup: {matchup:?}"));
    }
    let store = library.store.lock().map_err(|error| error.to_string())?;
    store
        .set_setting(&format!("{SELECTED_SETTING_PREFIX}{matchup}"), &id)
        .map_err(|error| error.to_string())?;
    cues.builds_changed();
    Ok(())
}

/// A build as the Builds tab edits it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildEdit {
    pub name: String,
    pub notes: String,
    pub maps: Vec<String>,
    pub steps: Vec<StepEdit>,
    pub reminders: Vec<ReminderView>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepEdit {
    pub at_seconds: f64,
    pub text: String,
    pub say: String,
    pub unit: String,
    pub count: u32,
    /// Empty in the form means none.
    pub supply: Option<u32>,
}

/// Longer builds are refused: a mistyped time, not a build order.
const MAX_STEP_SECONDS: f64 = 60.0 * 60.0;
/// The game's supply limit; a step's supply can't be past it.
const MAX_STEP_SUPPLY: u32 = 200;

/// Checks the edit and turns it into what the file holds.
fn new_build(edit: BuildEdit) -> Result<NewBuild, String> {
    let name = edit.name.trim();
    if name.is_empty() {
        return Err("the build needs a name".to_owned());
    }
    let mut steps = Vec::with_capacity(edit.steps.len());
    for (index, step) in edit.steps.iter().enumerate() {
        let number = index + 1;
        if !(0.0..=MAX_STEP_SECONDS).contains(&step.at_seconds) {
            return Err(format!("step {number}: the time is out of range"));
        }
        if step.text.trim().is_empty() {
            return Err(format!("step {number}: the text is empty"));
        }
        if step.count == 0 {
            return Err(format!("step {number}: the count must be at least 1"));
        }
        if step.supply.is_some_and(|supply| supply > MAX_STEP_SUPPLY) {
            return Err(format!(
                "step {number}: the supply can be at most {MAX_STEP_SUPPLY}"
            ));
        }
        steps.push(NewBuildStep::edited(
            step.at_seconds,
            &step.text,
            &step.say,
            &step.unit,
            step.count,
            step.supply,
        ));
    }
    steps.sort_by(|a, b| a.at_seconds.total_cmp(&b.at_seconds));
    let notes = edit.notes.trim();
    Ok(NewBuild {
        name: name.to_owned(),
        notes: (!notes.is_empty()).then(|| notes.to_owned()),
        maps: edited_maps(edit.maps),
        steps,
        reminders: reminders_from_views(edit.reminders)?,
    })
}

/// Trimmed, without blanks or repeats, in the order given.
fn edited_maps(maps: Vec<String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::with_capacity(maps.len());
    for map in maps {
        let map = map.trim();
        if !map.is_empty() && !kept.iter().any(|known| known == map) {
            kept.push(map.to_owned());
        }
    }
    kept
}

/// The reminders spoken in every game, whatever the build.
#[tauri::command]
pub fn general_reminders(folder: State<'_, BuildsFolder>) -> Result<Vec<ReminderView>, String> {
    let reminders = load_general_reminders(&folder.0).map_err(|error| error.to_string())?;
    Ok(reminders.into_iter().map(ReminderView::from).collect())
}

#[tauri::command]
pub fn save_general_reminders(
    folder: State<'_, BuildsFolder>,
    cues: State<'_, Arc<CueControl>>,
    reminders: Vec<ReminderView>,
) -> Result<(), String> {
    let reminders = reminders_from_views(reminders)?;
    save_general_reminders_file(&folder.0, &reminders).map_err(|error| error.to_string())?;
    cues.builds_changed();
    Ok(())
}

/// Saves over an existing build; its id (file name) stays, so its selection does too.
#[tauri::command]
pub fn save_build(
    folder: State<'_, BuildsFolder>,
    cues: State<'_, Arc<CueControl>>,
    id: String,
    build: BuildEdit,
) -> Result<(), String> {
    let build = new_build(build)?;
    overwrite_build(&folder.0, &id, &build).map_err(|error| error.to_string())?;
    cues.builds_changed();
    Ok(())
}

/// Saves as a new file in the matchup's folder (new builds and copies); returns its id.
#[tauri::command]
pub fn create_build(
    folder: State<'_, BuildsFolder>,
    cues: State<'_, Arc<CueControl>>,
    matchup: String,
    build: BuildEdit,
) -> Result<String, String> {
    let build = new_build(build)?;
    let id = save_new_build(&folder.0, &matchup, &build).map_err(|error| error.to_string())?;
    cues.builds_changed();
    Ok(id)
}

#[tauri::command]
pub fn delete_build(
    folder: State<'_, BuildsFolder>,
    cues: State<'_, Arc<CueControl>>,
    id: String,
) -> Result<(), String> {
    delete_build_file(&folder.0, &id).map_err(|error| error.to_string())?;
    cues.builds_changed();
    Ok(())
}

/// Names a step's `unit` can be checked against, for suggestions and hints.
#[tauri::command]
pub fn known_build_units() -> Vec<&'static str> {
    known_names()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepCheckView {
    pub planned_seconds: f64,
    /// The build's supply for the step, if it gives one.
    pub planned_supply: Option<u32>,
    pub text: String,
    pub count: u32,
    pub is_checked: bool,
    /// When the first one started; `None` if not checked or none were made.
    pub actual_seconds: Option<f64>,
    pub found: u32,
    pub is_estimated: bool,
    /// Supply used when the first one started.
    pub actual_supply: Option<u32>,
}

/// Planned vs actual: each step of the build against the game's replay.
#[tauri::command]
pub fn compare_build(
    folder: State<'_, BuildsFolder>,
    library: State<'_, Library>,
    game: GameRef,
    build_id: String,
    player_id: Option<u8>,
) -> Result<Vec<StepCheckView>, String> {
    let (builds, _) = load_builds(&folder.0);
    let build = builds
        .into_iter()
        .find(|build| build.id == build_id)
        .ok_or_else(|| format!("build {build_id} not found"))?;
    let (replay, owner) = load_game(&library, &game)?;
    let player_id = player_id.or_else(|| default_player(&game, &replay, owner));
    let player = shown_player(&replay, owner, player_id)
        .ok_or_else(|| format!("{game}: the replay has no players"))?;
    let empty = sc2_model::PlayerBuild {
        player_id: player.player_id,
        steps: Vec::new(),
        workers_built: 0,
    };
    let actual = replay.build_of(player.player_id).unwrap_or(&empty);
    let planned: Vec<PlannedStep> = build
        .steps
        .iter()
        .map(|step| PlannedStep {
            at_seconds: step.at_seconds,
            unit: Some(step.unit.clone()),
            count: step.count,
        })
        .collect();
    let evidence = start_evidence(&replay, player.player_id);
    let supply = supply_count(&replay.units, player.player_id, &evidence);
    let checks = check_build(&planned, &started_items(actual, &evidence, &supply));
    Ok(build
        .steps
        .into_iter()
        .zip(checks)
        .map(|(step, check)| step_check_view(step, check))
        .collect())
}

/// The build a game was played with, as far as is known.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedBuildView {
    /// Null when neither picked nor recorded live, or when "None" was picked.
    pub build_id: Option<String>,
    /// "picked" (on the game page), "live" (ran in live mode) or "none".
    pub source: &'static str,
}

/// `matchup` is the game's, from the shown player's side.
#[tauri::command]
pub fn planned_build(
    library: State<'_, Library>,
    game_id: i64,
    matchup: String,
) -> Result<PlannedBuildView, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let planned = store
        .planned_build(game_id, &matchup)
        .map_err(|error| error.to_string())?;
    Ok(match planned {
        PlannedBuild::Picked(id) => PlannedBuildView {
            build_id: Some(id),
            source: "picked",
        },
        PlannedBuild::NoPlan => PlannedBuildView {
            build_id: None,
            source: "picked",
        },
        PlannedBuild::Live(id) => PlannedBuildView {
            build_id: Some(id),
            source: "live",
        },
        PlannedBuild::Unknown => PlannedBuildView {
            build_id: None,
            source: "none",
        },
    })
}

/// Remembers which build a game was played with, null for no plan; only builds that exist can
/// be picked.
#[tauri::command]
pub fn pick_game_build(
    folder: State<'_, BuildsFolder>,
    library: State<'_, Library>,
    game_id: i64,
    build_id: Option<String>,
) -> Result<(), String> {
    if let Some(build_id) = &build_id {
        let (builds, _) = load_builds(&folder.0);
        if !builds.iter().any(|build| &build.id == build_id) {
            return Err(format!("build {build_id} not found"));
        }
    }
    let store = library.store.lock().map_err(|error| error.to_string())?;
    store
        .pick_game_build(game_id, build_id.as_deref())
        .map_err(|error| format!("game {game_id}: {error}"))
}

fn step_check_view(step: sc2_live::BuildOrderStep, check: StepCheck) -> StepCheckView {
    let (is_checked, actual_seconds, found, is_estimated, actual_supply) = match check {
        StepCheck::NotChecked => (false, None, 0, false, None),
        StepCheck::Checked {
            actual_start_seconds,
            found,
            is_estimated,
            actual_supply,
        } => (
            true,
            actual_start_seconds,
            found,
            is_estimated,
            actual_supply,
        ),
    };
    StepCheckView {
        planned_seconds: step.at_seconds,
        planned_supply: step.supply,
        text: step.text,
        count: step.count,
        is_checked,
        actual_seconds,
        found,
        is_estimated,
        actual_supply,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(id: &str, matchup: &str, maps: &[&str]) -> BuildOrder {
        BuildOrder {
            id: id.to_owned(),
            matchup: matchup.to_owned(),
            name: id.to_owned(),
            notes: None,
            maps: maps.iter().map(|map| (*map).to_owned()).collect(),
            steps: Vec::new(),
            reminders: Vec::new(),
        }
    }

    #[test]
    fn map_builds_come_first_then_any_map_builds() {
        let builds = || {
            vec![
                build("any", "PvZ", &[]),
                build("other-map", "PvZ", &["Other LE"]),
                build("this-map", "PvZ", &["Other LE", "This LE"]),
                build("other-matchup", "PvT", &[]),
            ]
        };
        let ids = |map: Option<&str>| -> Vec<String> {
            build_choices(builds(), "PvZ", map)
                .into_iter()
                .map(|build| build.id)
                .collect()
        };
        assert_eq!(ids(Some("This LE")), ["this-map", "any"]);
        assert_eq!(ids(None), ["any", "other-map", "this-map"]);
        assert_eq!(ids(Some("Unknown LE")), ["any"]);
    }

    #[test]
    fn roulette_skips_the_previous_build_when_it_can() {
        assert_eq!(roulette_index(0, None, 7), None);
        assert_eq!(roulette_index(1, Some(0), 7), Some(0));
        for random in 0..20 {
            let index = roulette_index(3, Some(1), random).unwrap();
            assert!(index < 3 && index != 1, "{random} gave {index}");
        }
        let drawn: std::collections::HashSet<usize> = (0..20)
            .filter_map(|random| roulette_index(3, None, random))
            .collect();
        assert_eq!(drawn.len(), 3);
    }

    #[test]
    fn bundled_example_build_parses() {
        let id = format!("{EXAMPLE_MATCHUP}/{EXAMPLE_FILE}");
        let build = sc2_live::parse_build(&id, EXAMPLE_MATCHUP, EXAMPLE_BUILD).unwrap();
        assert!(build.steps.len() > 10);
    }
}

/// Whether the Builds tab holds edits not saved yet; closing the main window asks first then.
#[derive(Default)]
pub struct UnsavedEdits(pub AtomicBool);

/// Sent to the main window when it was asked to close with unsaved edits; it closes itself
/// through [`close_main_window`] once the edits may go.
pub const CLOSE_REQUESTED_EVENT: &str = "close-requested";

#[tauri::command]
pub fn set_unsaved_edits(unsaved: State<'_, UnsavedEdits>, has_unsaved: bool) {
    unsaved.0.store(has_unsaved, Ordering::Relaxed);
}

/// Closes the calling window without asking again: the user already chose to drop the edits.
#[tauri::command]
pub fn close_main_window(
    window: tauri::Window,
    unsaved: State<'_, UnsavedEdits>,
) -> Result<(), String> {
    unsaved.0.store(false, Ordering::Relaxed);
    window.destroy().map_err(|error| error.to_string())
}
