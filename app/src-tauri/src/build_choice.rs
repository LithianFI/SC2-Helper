//! Which build the Live tab and cues follow: the one picked per matchup, narrowed by the map the
//! user is on, or one drawn by build order roulette.

use crate::cues::CueControl;
use crate::library::Library;
use crate::setting_values::{flag_text, read_flag};
use sc2_live::{BuildOrder, is_matchup, load_builds};
use sc2_store::{Store, StoreResult};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use tauri::State;

const SELECTED_SETTING_PREFIX: &str = "build.";
/// The map chosen on the Live tab; empty for none.
const LIVE_MAP_SETTING: &str = "live.map";
const ROULETTE_SETTING: &str = "live.build_roulette";

pub(crate) fn selected_id(store: &Store, matchup: &str) -> StoreResult<Option<String>> {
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
    let is_roulette = read_flag(store, ROULETTE_SETTING)?;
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
    let store = library.store()?;
    load_live_build_options(&store).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn set_live_build_options(
    library: State<'_, Library>,
    cues: State<'_, Arc<CueControl>>,
    options: LiveBuildOptions,
) -> Result<(), String> {
    let map = options.map.as_deref().map(str::trim).unwrap_or("");
    let store = library.store()?;
    store
        .set_setting(LIVE_MAP_SETTING, map)
        .and_then(|()| store.set_setting(ROULETTE_SETTING, flag_text(options.is_roulette)))
        .map_err(|error| error.to_string())?;
    cues.builds_changed();
    Ok(())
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
    let store = library.store()?;
    store
        .set_setting(&format!("{SELECTED_SETTING_PREFIX}{matchup}"), &id)
        .map_err(|error| error.to_string())?;
    cues.builds_changed();
    Ok(())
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
            speak_until_seconds: None,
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
}
