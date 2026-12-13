//! Planned vs actual build: matches a build order's steps to what the replay shows.
//!
//! Replays record when structures and warp-ins *start*, but only when trained units and
//! research *finish*. Those start times are estimated by subtracting the build time
//! (without Chrono Boost, so a boosted item's estimate is a little early).

use sc2_model::{BuildStepKind, PlayerBuild};

/// A step of the plan, as far as checking it needs.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedStep {
    pub at_seconds: f64,
    /// What to look for: a unit, structure or upgrade name, spaces and case ignored
    /// (`Cybernetics Core`, `WarpGateResearch`). `None` if the step can't be checked.
    pub unit: Option<String>,
    /// How many of it the step asks for.
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StepCheck {
    /// No unit to look for (e.g. "Scout with the first Probe").
    NotChecked,
    /// `found` of `count` were made; `None` start when none were.
    Checked {
        actual_start_seconds: Option<f64>,
        found: u32,
        /// The start time was worked out from a finish time.
        is_estimated: bool,
    },
}

/// Something started further than this from the plan's time was not that step: an
/// 8:19 Shield Battery is not a missed 4:05 one done late.
const MATCH_WINDOW_SECONDS: f64 = 60.0;

/// Game seconds to train or research, at Faster speed (LotV balance, patch 5.0.x).
/// Only needed for items whose replay time is when they finish.
const BUILD_SECONDS: &[(&str, f64)] = &[
    ("Zealot", 27.0),
    ("Stalker", 30.0),
    ("Sentry", 26.0),
    ("Adept", 30.0),
    ("HighTemplar", 39.0),
    ("DarkTemplar", 39.0),
    ("Immortal", 39.0),
    ("Colossus", 54.0),
    ("Disruptor", 36.0),
    ("Observer", 21.0),
    ("WarpPrism", 36.0),
    ("Phoenix", 25.0),
    ("VoidRay", 43.0),
    ("Oracle", 37.0),
    ("Tempest", 43.0),
    ("Carrier", 64.0),
    ("Mothership", 89.0),
    ("WarpGateResearch", 100.0),
    ("Charge", 100.0),
    ("BlinkTech", 121.0),
    ("AdeptPiercingAttack", 100.0),
    ("PsiStormTech", 79.0),
    ("DarkTemplarBlinkUpgrade", 121.0),
    ("ExtendedThermalLance", 100.0),
    ("ObserverGraviticBooster", 57.0),
    ("GraviticDrive", 57.0),
    ("PhoenixRangeUpgrade", 64.0),
    ("VoidRaySpeedUpgrade", 57.0),
    ("TempestGroundAttackUpgrade", 79.0),
    ("ProtossGroundWeaponsLevel1", 129.0),
    ("ProtossGroundWeaponsLevel2", 154.0),
    ("ProtossGroundWeaponsLevel3", 179.0),
    ("ProtossGroundArmorsLevel1", 129.0),
    ("ProtossGroundArmorsLevel2", 154.0),
    ("ProtossGroundArmorsLevel3", 179.0),
    ("ProtossShieldsLevel1", 129.0),
    ("ProtossShieldsLevel2", 154.0),
    ("ProtossShieldsLevel3", 179.0),
    ("ProtossAirWeaponsLevel1", 129.0),
    ("ProtossAirWeaponsLevel2", 154.0),
    ("ProtossAirWeaponsLevel3", 179.0),
    ("ProtossAirArmorsLevel1", 129.0),
    ("ProtossAirArmorsLevel2", 154.0),
    ("ProtossAirArmorsLevel3", 179.0),
];

/// Structures, whose replay time is already the start.
const STRUCTURES: &[&str] = &[
    "Nexus",
    "Pylon",
    "Assimilator",
    "Gateway",
    "Forge",
    "CyberneticsCore",
    "PhotonCannon",
    "ShieldBattery",
    "TwilightCouncil",
    "RoboticsFacility",
    "Stargate",
    "TemplarArchive",
    "DarkShrine",
    "RoboticsBay",
    "FleetBeacon",
];

/// Replay names that count as another for matching (a gas on a rich geyser is still a gas).
const ALIASES: &[(&str, &str)] = &[("AssimilatorRich", "Assimilator")];

/// Lower case without spaces or punctuation, so "Cybernetics Core" matches "CyberneticsCore".
fn normalize(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// Every name a plan's `unit` can be checked against, e.g. for suggestions while editing.
pub fn known_names() -> Vec<&'static str> {
    BUILD_SECONDS
        .iter()
        .map(|(known, _)| *known)
        .chain(STRUCTURES.iter().copied())
        .collect()
}

/// The replay name for a plan's name, if it is one this module knows.
pub fn known_name(name: &str) -> Option<&'static str> {
    let wanted = normalize(name);
    BUILD_SECONDS
        .iter()
        .map(|(known, _)| *known)
        .chain(STRUCTURES.iter().copied())
        .find(|known| normalize(known) == wanted)
}

/// Something the player started, with its start time on the game clock.
#[derive(Debug, Clone, PartialEq)]
pub struct StartedItem {
    /// The replay name, e.g. `CyberneticsCore`.
    pub name: &'static str,
    pub start_seconds: f64,
    /// Worked out from a finish time (no Chrono assumed), so possibly a little early.
    pub is_estimated: bool,
}

/// The Protoss items of the build this module knows, by start time.
pub fn started_items(build: &PlayerBuild) -> Vec<StartedItem> {
    let mut items: Vec<StartedItem> = build
        .steps
        .iter()
        .filter_map(|step| {
            let replay_name = ALIASES
                .iter()
                .find(|(alias, _)| *alias == step.name)
                .map_or(step.name.as_str(), |(_, name)| name);
            let name = known_name(replay_name)?;
            let at = step.at.as_seconds();
            let build_seconds = match step.kind {
                BuildStepKind::Started => None,
                BuildStepKind::Produced | BuildStepKind::Researched => BUILD_SECONDS
                    .iter()
                    .find(|(known, _)| *known == name)
                    .map(|(_, seconds)| *seconds),
            };
            Some(StartedItem {
                name,
                start_seconds: (at - build_seconds.unwrap_or(0.0)).max(0.0),
                is_estimated: build_seconds.is_some(),
            })
        })
        .collect();
    items.sort_by(|a, b| a.start_seconds.total_cmp(&b.start_seconds));
    items
}

/// Each planned step is matched, in plan order, to the earliest actual items of its kind
/// within [`MATCH_WINDOW_SECONDS`] of it that no earlier step took.
pub fn check_build(planned: &[PlannedStep], actual: &PlayerBuild) -> Vec<StepCheck> {
    let items = started_items(actual);
    let mut is_used = vec![false; items.len()];
    planned
        .iter()
        .map(|step| {
            let Some(name) = step.unit.as_deref().and_then(known_name) else {
                return StepCheck::NotChecked;
            };
            let matches: Vec<usize> = (0..items.len())
                .filter(|&index| {
                    !is_used[index]
                        && items[index].name == name
                        && (items[index].start_seconds - step.at_seconds).abs()
                            <= MATCH_WINDOW_SECONDS
                })
                .take(step.count as usize)
                .collect();
            for &index in &matches {
                is_used[index] = true;
            }
            let first = matches.first().map(|&index| &items[index]);
            StepCheck::Checked {
                actual_start_seconds: first.map(|item| item.start_seconds),
                found: matches.len() as u32,
                is_estimated: first.is_some_and(|item| item.is_estimated),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::{BuildStep, GameLoop};

    fn actual(steps: &[(f64, BuildStepKind, &str)]) -> PlayerBuild {
        PlayerBuild {
            player_id: 1,
            steps: steps
                .iter()
                .map(|&(seconds, kind, name)| BuildStep {
                    at: GameLoop::from_seconds(seconds),
                    kind,
                    name: name.to_owned(),
                })
                .collect(),
            workers_built: 0,
        }
    }

    fn plan(at_seconds: f64, unit: &str, count: u32) -> PlannedStep {
        PlannedStep {
            at_seconds,
            unit: Some(unit.to_owned()),
            count,
        }
    }

    fn start(check: &StepCheck) -> f64 {
        match check {
            StepCheck::Checked {
                actual_start_seconds: Some(seconds),
                ..
            } => *seconds,
            other => panic!("no start: {other:?}"),
        }
    }

    #[test]
    fn matches_steps_in_order_and_skips_used_ones() {
        let game = actual(&[
            (18.0, BuildStepKind::Started, "Pylon"),
            (60.0, BuildStepKind::Started, "Pylon"),
        ]);
        let checks = check_build(&[plan(20.0, "Pylon", 1), plan(50.0, "Pylon", 1)], &game);
        assert!((start(&checks[0]) - 18.0).abs() < 0.1);
        assert!((start(&checks[1]) - 60.0).abs() < 0.1);
    }

    #[test]
    fn names_ignore_spaces_and_case() {
        let game = actual(&[(98.0, BuildStepKind::Started, "CyberneticsCore")]);
        let checks = check_build(&[plan(95.0, "cybernetics core", 1)], &game);
        assert!((start(&checks[0]) - 98.0).abs() < 0.1);
    }

    #[test]
    fn finish_times_become_estimated_starts() {
        let game = actual(&[
            (156.0, BuildStepKind::Produced, "Adept"),
            (237.0, BuildStepKind::Researched, "WarpGateResearch"),
        ]);
        let checks = check_build(
            &[
                plan(126.0, "Adept", 1),
                plan(137.0, "Warp Gate Research", 1),
            ],
            &game,
        );
        assert!((start(&checks[0]) - 126.0).abs() < 0.1);
        assert!((start(&checks[1]) - 137.0).abs() < 0.1);
        assert!(matches!(
            checks[0],
            StepCheck::Checked {
                is_estimated: true,
                ..
            }
        ));
    }

    #[test]
    fn counts_partial_and_missing() {
        let game = actual(&[
            (217.0, BuildStepKind::Started, "Gateway"),
            (220.0, BuildStepKind::Started, "Gateway"),
        ]);
        let checks = check_build(&[plan(217.0, "Gateway", 3), plan(300.0, "Forge", 1)], &game);
        assert!(matches!(checks[0], StepCheck::Checked { found: 2, .. }));
        assert_eq!(
            checks[1],
            StepCheck::Checked {
                actual_start_seconds: None,
                found: 0,
                is_estimated: false
            }
        );
    }

    #[test]
    fn far_off_items_are_missed_and_left_for_later_steps() {
        let game = actual(&[(499.0, BuildStepKind::Started, "ShieldBattery")]);
        let checks = check_build(
            &[
                plan(245.0, "ShieldBattery", 1),
                plan(480.0, "Shield Battery", 1),
            ],
            &game,
        );
        assert!(matches!(checks[0], StepCheck::Checked { found: 0, .. }));
        assert!((start(&checks[1]) - 499.0).abs() < 0.1);
    }

    #[test]
    fn rich_gas_counts_as_gas() {
        let game = actual(&[(50.0, BuildStepKind::Started, "AssimilatorRich")]);
        let checks = check_build(&[plan(50.0, "Assimilator", 1)], &game);
        assert!((start(&checks[0]) - 50.0).abs() < 0.1);
    }

    #[test]
    fn unknown_or_missing_unit_is_not_checked() {
        let game = actual(&[]);
        let mut scouting = plan(30.0, "Scout", 1);
        let checks = check_build(&[scouting.clone()], &game);
        assert_eq!(checks, vec![StepCheck::NotChecked]);
        scouting.unit = None;
        assert_eq!(check_build(&[scouting], &game), vec![StepCheck::NotChecked]);
    }
}
