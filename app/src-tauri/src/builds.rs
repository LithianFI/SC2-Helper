//! Build-order files for live mode: `<app data>/builds/<matchup>/*.toml`, read on every
//! request so edits show up without restarting: listing, editing and the reminders. Which build
//! is followed is in `build_choice`, planned vs actual in `planned`.

use crate::build_choice::selected_id;
use crate::cues::CueControl;
use crate::library::Library;
use sc2_analysis::known_names;
use sc2_live::{
    BuildOrder, NewBuild, NewBuildStep, Reminder, delete_build as delete_build_file, load_builds,
    load_general_reminders, overwrite_build, save_general_reminders as save_general_reminders_file,
    save_new_build, spoken_text,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;

const BUILDS_FOLDER: &str = "builds";
const EXAMPLE_MATCHUP: &str = "PvZ";
const EXAMPLE_FILE: &str = "dt-prism-example.toml";
const EXAMPLE_BUILD: &str = include_str!("../builds/PvZ/dt-prism-example.toml");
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
    /// Steps after this are shown, not spoken; none means all game.
    pub speak_until_seconds: Option<f64>,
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
    /// Spoken as a cue; silent steps are still shown and checked.
    pub speak: bool,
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
        speak_until_seconds: build.speak_until_seconds,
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
                speak: step.speak,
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
    let store = library.store()?;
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

/// A build as the Builds tab edits it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildEdit {
    pub name: String,
    pub notes: String,
    pub maps: Vec<String>,
    pub speak_until_seconds: Option<f64>,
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
    pub speak: bool,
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
            step.speak,
        ));
    }
    steps.sort_by(|a, b| a.at_seconds.total_cmp(&b.at_seconds));
    if edit
        .speak_until_seconds
        .is_some_and(|until| !(0.0..=MAX_STEP_SECONDS).contains(&until))
    {
        return Err("\"speak steps until\" is out of range".to_owned());
    }
    let notes = edit.notes.trim();
    Ok(NewBuild {
        name: name.to_owned(),
        notes: (!notes.is_empty()).then(|| notes.to_owned()),
        maps: edited_maps(edit.maps),
        speak_until_seconds: edit.speak_until_seconds,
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

/// A step's wording, for showing what its cue will say.
#[derive(Debug, Deserialize)]
pub struct StepWording {
    pub text: String,
    pub say: String,
}

/// What each step's cue says (its `say`, else its text in short), as the announcer speaks it.
#[tauri::command]
pub fn spoken_step_texts(steps: Vec<StepWording>) -> Vec<String> {
    steps
        .iter()
        .map(|step| spoken_text(&step.text, Some(&step.say)))
        .collect()
}

/// Names a step's `unit` can be checked against, for suggestions and hints.
#[tauri::command]
pub fn known_build_units() -> Vec<&'static str> {
    known_names()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_example_build_parses() {
        let id = format!("{EXAMPLE_MATCHUP}/{EXAMPLE_FILE}");
        let build = sc2_live::parse_build(&id, EXAMPLE_MATCHUP, EXAMPLE_BUILD).unwrap();
        assert!(build.steps.len() > 10);
    }
}
