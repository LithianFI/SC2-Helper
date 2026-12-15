//! Worker count targets per 1v1 matchup, e.g. 44 workers by 5:00 and 66 by 7:00 in PvZ. Games are
//! compared with them on the game page and in Trends (`workerTargets.ts`).

use crate::library::Library;
use serde::{Deserialize, Serialize};
use tauri::State;

/// Stored as "PvZ=5:44,7:66;ZvT=4:38": matchups, then minute:workers pairs.
const WORKER_TARGETS_SETTING: &str = "workers.targets";
const MATCHUP_SEPARATOR: char = ';';
const MATCHUP_ASSIGN: char = '=';
const TARGET_SEPARATOR: char = ',';
const PAIR_SEPARATOR: char = ':';
const RACE_LETTERS: &str = "PTZR";
/// A short list: more than this is a typo or a different tool.
const MAX_TARGETS_PER_MATCHUP: usize = 8;
const MAX_MINUTE: u32 = 60;
const MAX_WORKERS: u32 = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerTarget {
    /// Whole game minutes: the target is for m:00.
    pub minute: u32,
    pub workers: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchupTargets {
    /// E.g. "PvZ": the player's race first.
    pub matchup: String,
    /// In time order.
    pub targets: Vec<WorkerTarget>,
}

#[tauri::command]
pub fn worker_targets(library: State<'_, Library>) -> Result<Vec<MatchupTargets>, String> {
    let store = library.store.lock().map_err(|error| error.to_string())?;
    let saved = store
        .setting(WORKER_TARGETS_SETTING)
        .map_err(|error| error.to_string())?;
    Ok(saved.as_deref().map(from_setting).unwrap_or_default())
}

#[tauri::command]
pub fn set_worker_targets(
    library: State<'_, Library>,
    targets: Vec<MatchupTargets>,
) -> Result<(), String> {
    for matchup in &targets {
        validate(matchup)?;
    }
    let store = library.store.lock().map_err(|error| error.to_string())?;
    store
        .set_setting(WORKER_TARGETS_SETTING, &to_setting(&targets))
        .map_err(|error| error.to_string())
}

fn validate(matchup: &MatchupTargets) -> Result<(), String> {
    if !is_matchup(&matchup.matchup) {
        return Err(format!("not a 1v1 matchup: {:?}", matchup.matchup));
    }
    if matchup.targets.len() > MAX_TARGETS_PER_MATCHUP {
        return Err(format!(
            "at most {MAX_TARGETS_PER_MATCHUP} targets per matchup"
        ));
    }
    let is_in_order = matchup
        .targets
        .windows(2)
        .all(|pair| pair[0].minute < pair[1].minute);
    let is_in_range = matchup.targets.iter().all(|target| {
        (1..=MAX_MINUTE).contains(&target.minute) && (1..=MAX_WORKERS).contains(&target.workers)
    });
    if !is_in_order || !is_in_range {
        return Err(format!(
            "{}: targets need different minutes, 1 to {MAX_MINUTE}, in order, and 1 to {MAX_WORKERS} workers",
            matchup.matchup
        ));
    }
    Ok(())
}

/// "PvZ": a race letter each side.
fn is_matchup(text: &str) -> bool {
    let letters: Vec<char> = text.chars().collect();
    matches!(letters.as_slice(), [own, 'v', other]
        if RACE_LETTERS.contains(*own) && RACE_LETTERS.contains(*other))
}

fn to_setting(targets: &[MatchupTargets]) -> String {
    targets
        .iter()
        .filter(|matchup| !matchup.targets.is_empty())
        .map(|matchup| {
            let pairs: Vec<String> = matchup
                .targets
                .iter()
                .map(|target| format!("{}{PAIR_SEPARATOR}{}", target.minute, target.workers))
                .collect();
            format!(
                "{}{MATCHUP_ASSIGN}{}",
                matchup.matchup,
                pairs.join(&TARGET_SEPARATOR.to_string())
            )
        })
        .collect::<Vec<_>>()
        .join(&MATCHUP_SEPARATOR.to_string())
}

/// Unreadable or invalid matchups are left out, so one bad entry doesn't lose the rest.
fn from_setting(text: &str) -> Vec<MatchupTargets> {
    text.split(MATCHUP_SEPARATOR)
        .filter_map(|entry| {
            let (matchup, pairs) = entry.split_once(MATCHUP_ASSIGN)?;
            let targets = pairs
                .split(TARGET_SEPARATOR)
                .map(|pair| {
                    let (minute, workers) = pair.split_once(PAIR_SEPARATOR)?;
                    Some(WorkerTarget {
                        minute: minute.parse().ok()?,
                        workers: workers.parse().ok()?,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            let parsed = MatchupTargets {
                matchup: matchup.to_owned(),
                targets,
            };
            validate(&parsed).ok().map(|()| parsed)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(matchup: &str, pairs: &[(u32, u32)]) -> MatchupTargets {
        MatchupTargets {
            matchup: matchup.to_owned(),
            targets: pairs
                .iter()
                .map(|&(minute, workers)| WorkerTarget { minute, workers })
                .collect(),
        }
    }

    #[test]
    fn round_trips() {
        let saved = vec![
            targets("PvZ", &[(5, 44), (7, 66)]),
            targets("ZvT", &[(4, 38)]),
        ];
        assert_eq!(to_setting(&saved), "PvZ=5:44,7:66;ZvT=4:38");
        assert_eq!(from_setting(&to_setting(&saved)), saved);
    }

    #[test]
    fn bad_entries_are_left_out() {
        let read = from_setting("PvZ=5:44;XvY=5:40;PvT=7:60,5:40;TvZ=5:x;ZvP=0:10;ZvZ=4:30");
        assert_eq!(
            read,
            vec![targets("PvZ", &[(5, 44)]), targets("ZvZ", &[(4, 30)])]
        );
        assert!(from_setting("").is_empty());
    }

    #[test]
    fn rejects_out_of_order_or_out_of_range_targets() {
        assert!(validate(&targets("PvZ", &[(5, 44), (7, 66)])).is_ok());
        assert!(validate(&targets("PvZ", &[(7, 66), (5, 44)])).is_err());
        assert!(validate(&targets("PvZ", &[(5, 44), (5, 50)])).is_err());
        assert!(validate(&targets("PvZ", &[(5, 0)])).is_err());
        assert!(validate(&targets("PvZ", &[(61, 80)])).is_err());
        assert!(validate(&targets("P v Z", &[(5, 44)])).is_err());
    }

    #[test]
    fn empty_lists_are_not_stored() {
        assert_eq!(
            to_setting(&[targets("PvZ", &[]), targets("ZvT", &[(4, 38)])]),
            "ZvT=4:38"
        );
    }
}
