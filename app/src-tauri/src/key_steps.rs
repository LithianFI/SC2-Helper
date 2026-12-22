//! "Key steps only": which build steps are worth a spoken cue mid-game. Tech, expansions,
//! production, upgrades and the first of each unit stay spoken; supply, gas, workers, Chrono
//! Boost and repeats of a unit go silent (still shown on Live and the overlay).

use sc2_analysis::is_structure;
use std::collections::HashSet;

/// Routine steps, by name with spaces and case left out.
const ROUTINE: &[&str] = &[
    "probe",
    "scv",
    "drone",
    "pylon",
    "supplydepot",
    "overlord",
    "assimilator",
    "assimilatorrich",
    "refinery",
    "refineryrich",
    "extractor",
    "extractorrich",
];
/// Drafted Chrono steps read "Chrono Boost: Nexus".
const CHRONO_PREFIX: &str = "chronoboost";

/// For each step's unit (or its text, when it has none), whether to speak it.
pub fn key_steps<S: AsRef<str>>(units: &[S]) -> Vec<bool> {
    let mut seen = HashSet::new();
    units
        .iter()
        .map(|unit| {
            let name = normalize(unit.as_ref());
            let is_routine = ROUTINE.contains(&name.as_str()) || name.starts_with(CHRONO_PREFIX);
            // A second Gateway is a decision; a second Stalker is just production.
            let is_repeat = !seen.insert(name) && !is_structure(unit.as_ref());
            !is_routine && !is_repeat
        })
        .collect()
}

/// Lower case without spaces or punctuation, as the checker compares names.
fn normalize(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// Spoken: whether "Key steps only" keeps each step.
#[tauri::command]
pub fn key_build_steps(units: Vec<String>) -> Vec<bool> {
    key_steps(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routine_steps_and_repeated_units_go_silent() {
        let units = [
            "Probe",
            "Pylon",
            "Gateway",
            "Assimilator",
            "Cybernetics Core",
            "Chrono Boost: Nexus",
            "Stalker",
            "Stalker",
            "Gateway",
            "WarpGateResearch",
            "Scout the natural",
        ];
        assert_eq!(
            key_steps(&units),
            [
                false, false, true, false, true, false, true, false, true, true, true
            ]
        );
    }
}
