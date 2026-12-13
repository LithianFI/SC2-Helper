//! Build-order files for live mode: `<app data>/builds/<matchup>/*.toml`, read on every
//! request so edits show up without restarting. The chosen build per matchup is a store setting.

use crate::library::Library;
use sc2_live::{BuildOrder, is_matchup, load_builds};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::State;

const BUILDS_FOLDER: &str = "builds";
const EXAMPLE_MATCHUP: &str = "PvZ";
const EXAMPLE_FILE: &str = "dt-prism-example.toml";
const EXAMPLE_BUILD: &str = include_str!("../builds/PvZ/dt-prism-example.toml");
const SELECTED_SETTING_PREFIX: &str = "build.";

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
    pub steps: Vec<BuildStepView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildStepView {
    pub at_seconds: f64,
    pub text: String,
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
        steps: build
            .steps
            .into_iter()
            .map(|step| BuildStepView {
                at_seconds: step.at_seconds,
                text: step.text,
            })
            .collect(),
    }
}

#[tauri::command]
pub fn list_builds(
    folder: State<'_, BuildsFolder>,
    library: State<'_, Library>,
) -> Result<BuildsView, String> {
    let (builds, errors) = load_builds(&folder.0);
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let mut selected = HashMap::new();
    for build in &builds {
        if selected.contains_key(&build.matchup) {
            continue;
        }
        let key = format!("{SELECTED_SETTING_PREFIX}{}", build.matchup);
        if let Some(id) = store.setting(&key).map_err(|error| error.to_string())? {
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
    matchup: String,
    id: String,
) -> Result<(), String> {
    if !is_matchup(&matchup) {
        return Err(format!("not a 1v1 matchup: {matchup:?}"));
    }
    let store = library.store.lock().map_err(|error| error.to_string())?;
    store
        .set_setting(&format!("{SELECTED_SETTING_PREFIX}{matchup}"), &id)
        .map_err(|error| error.to_string())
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
