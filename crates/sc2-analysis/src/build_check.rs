//! Planned vs actual build: matches a build order's steps to what the replay shows.
//!
//! Replays record when structures and warp-ins *start*, but only when trained units, morphs
//! and research *finish*. Research starts are taken from the player's research command. A trained
//! unit's start is its finish less its training time, worked back through its building's Chrono
//! Boosts; only research without a command is estimated (finish less research time).

use crate::build_times::{
    ALIASES, STRUCTURE_MORPHS, STRUCTURES, build_seconds, display_name, known_replay_names,
};
use crate::chrono::{CHRONO_SPEED_MULTIPLIER, work_start};
use crate::period::Period;
use crate::supply_count::SupplyCount;
use sc2_model::{BuildStep, BuildStepKind, GameLoop, PlayerBuild, UnitTag};
use std::collections::HashMap;

/// Chrono Boost is the only speed-up, so research takes at least this share of its time.
const FASTEST_RESEARCH_SHARE: f64 = 1.0 / CHRONO_SPEED_MULTIPLIER;
/// Leeway around the window a research command is looked for in: build times are whole seconds.
const RESEARCH_SLACK_SECONDS: f64 = 3.0;
/// Units a Gateway trains; it trains them twice as fast once Warp Gate research is done.
pub(crate) const GATEWAY_UNITS: &[&str] = &[
    "Zealot",
    "Stalker",
    "Adept",
    "Sentry",
    "HighTemplar",
    "DarkTemplar",
];

/// A research command the player gave, e.g. Blink at the Twilight Council. Commands also come
/// from clicks that failed (too few resources), so not every one started the research.
#[derive(Debug, Clone, PartialEq)]
pub struct ResearchCommand {
    pub at: GameLoop,
    /// The replay name, e.g. `BlinkTech`.
    pub name: &'static str,
}

/// What the replay shows about when things started, beyond the build steps themselves; see
/// [`crate::start_evidence`]. The default (none) estimates research from its finish.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StartEvidence {
    /// The player's research commands, for exact research starts.
    pub research: Vec<ResearchCommand>,
    /// Each building's Chrono Boost windows, merged and in time order, for training starts.
    pub boosts: HashMap<UnitTag, Vec<Period>>,
    /// When the player's Warp Gate research finished, after which Gateways train faster.
    pub warp_gate_done: Option<GameLoop>,
}

/// When a build step started on the game clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepStart {
    pub seconds: f64,
    /// Worked out from the finish time rather than seen in the replay.
    pub is_estimated: bool,
}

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
        /// Supply used when the first one started.
        actual_supply: Option<u32>,
    },
}

/// Something started further than this from the plan's time was not that step: an
/// 8:19 Shield Battery is not a missed 4:05 one done late.
const MATCH_WINDOW_SECONDS: f64 = 60.0;

/// Lower case without spaces or punctuation, so "Cybernetics Core" matches "CyberneticsCore".
fn normalize(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// Every name a plan's `unit` can be checked against, e.g. for suggestions while editing:
/// the in-game name where the replay name is unreadable (`Metabolic Boost`).
pub fn known_names() -> Vec<&'static str> {
    known_replay_names()
        .map(|name| display_name(name).unwrap_or(name))
        .collect()
}

/// The replay name for a plan's name (replay or in-game), if it is one this module knows.
pub fn known_name(name: &str) -> Option<&'static str> {
    let wanted = normalize(name);
    known_replay_names().find(|known| {
        normalize(known) == wanted
            || display_name(known).is_some_and(|shown| normalize(shown) == wanted)
    })
}

/// Whether a plan's name (replay or in-game) is a structure or add-on, morphed ones included.
pub fn is_structure(name: &str) -> bool {
    known_name(name)
        .is_some_and(|known| STRUCTURES.contains(&known) || STRUCTURE_MORPHS.contains(&known))
}

/// Something the player started, with its start time on the game clock.
#[derive(Debug, Clone, PartialEq)]
pub struct StartedItem {
    /// The replay name, e.g. `CyberneticsCore`.
    pub name: &'static str,
    pub start_seconds: f64,
    /// Worked out from a finish time (no Chrono assumed), so possibly a little early.
    pub is_estimated: bool,
    /// Research or an upgrade, rather than a unit or structure.
    pub is_research: bool,
    /// Supply used when it started, its own not included ("14 Pylon").
    pub supply: u32,
}

/// The items of the build this module knows, by start time.
pub fn started_items(
    build: &PlayerBuild,
    evidence: &StartEvidence,
    supply: &SupplyCount,
) -> Vec<StartedItem> {
    let mut items: Vec<StartedItem> = build
        .steps
        .iter()
        .filter_map(|step| {
            let name = known_name(replay_name(step))?;
            let start = step_start(step, evidence);
            Some(StartedItem {
                name,
                start_seconds: start.seconds,
                is_estimated: start.is_estimated,
                is_research: step.kind == BuildStepKind::Researched,
                supply: supply.before_seconds(start.seconds),
            })
        })
        .collect();
    items.sort_by(|a, b| a.start_seconds.total_cmp(&b.start_seconds));
    items
}

/// When `step` started: as recorded for structures and warp-ins; from the research command for
/// research; worked back from the finish for trained units and morphs (exact: training runs at a
/// fixed speed apart from Chrono Boost, and a supply-blocked unit has not started yet); for research
/// without a command, its finish less its research time. Unknown items keep their recorded time.
pub fn step_start(step: &BuildStep, evidence: &StartEvidence) -> StepStart {
    let at = step.at.as_seconds();
    let recorded = StepStart {
        seconds: at,
        is_estimated: false,
    };
    let Some(duration) = known_name(replay_name(step)).and_then(build_seconds) else {
        return recorded;
    };
    match step.kind {
        BuildStepKind::Started => recorded,
        BuildStepKind::Produced => {
            let boosts = step
                .producer
                .and_then(|producer| evidence.boosts.get(&producer))
                .map_or(&[][..], Vec::as_slice);
            let doubled_from = evidence
                .warp_gate_done
                .filter(|_| GATEWAY_UNITS.contains(&step.name.as_str()));
            StepStart {
                seconds: work_start(step.at, duration, boosts, doubled_from).as_seconds(),
                is_estimated: false,
            }
        }
        BuildStepKind::Researched => match research_start(step, duration, &evidence.research) {
            Some(seconds) => StepStart {
                seconds,
                is_estimated: false,
            },
            None => StepStart {
                seconds: (at - duration).max(0.0),
                is_estimated: true,
            },
        },
    }
}

/// The last command for this research between the earliest it could have started (its full time
/// before the finish) and the latest (fully boosted); earlier ones in that span were failed clicks.
fn research_start(step: &BuildStep, duration: f64, research: &[ResearchCommand]) -> Option<f64> {
    let finish = step.at.as_seconds();
    let earliest = finish - duration - RESEARCH_SLACK_SECONDS;
    let latest = finish - duration * FASTEST_RESEARCH_SHARE + RESEARCH_SLACK_SECONDS;
    research
        .iter()
        .filter(|command| command.name == step.name)
        .map(|command| command.at.as_seconds())
        .filter(|&seconds| earliest <= seconds && seconds <= latest)
        .reduce(f64::max)
}

/// The step's name with aliases resolved (a gas on a rich geyser is still a gas).
fn replay_name(step: &BuildStep) -> &str {
    ALIASES
        .iter()
        .find(|(alias, _)| *alias == step.name)
        .map_or(step.name.as_str(), |(_, name)| name)
}

/// Each planned step is matched, in plan order, to the earliest actual items of its kind
/// within [`MATCH_WINDOW_SECONDS`] of it that no earlier step took. `items` are the game's
/// [`started_items`].
pub fn check_build(planned: &[PlannedStep], items: &[StartedItem]) -> Vec<StepCheck> {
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
                actual_supply: first.map(|item| item.supply),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's started items, without research commands.
    fn actual(steps: &[(f64, BuildStepKind, &str)]) -> Vec<StartedItem> {
        started_items(
            &build(steps),
            &StartEvidence::default(),
            &SupplyCount::default(),
        )
    }

    fn build(steps: &[(f64, BuildStepKind, &str)]) -> PlayerBuild {
        PlayerBuild {
            player_id: 1,
            steps: steps
                .iter()
                .map(|&(seconds, kind, name)| BuildStep {
                    at: GameLoop::from_seconds(seconds),
                    kind,
                    name: name.to_owned(),
                    producer: None,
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
    fn finish_times_become_starts_estimated_only_for_research_without_a_command() {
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
                is_estimated: false,
                ..
            }
        ));
        assert!(matches!(
            checks[1],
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
                is_estimated: false,
                actual_supply: None,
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
    fn terran_and_zerg_morphs_and_research_are_estimated() {
        let game = actual(&[
            (82.0, BuildStepKind::Produced, "OrbitalCommand"),
            (200.0, BuildStepKind::Produced, "Lair"),
            (228.0, BuildStepKind::Researched, "zerglingmovementspeed"),
            (40.0, BuildStepKind::Started, "ExtractorRich"),
        ]);
        let checks = check_build(
            &[
                plan(40.0, "Extractor", 1),
                plan(57.0, "Orbital Command", 1),
                plan(143.0, "Lair", 1),
                plan(149.0, "Metabolic Boost", 1),
            ],
            &game,
        );
        assert!((start(&checks[0]) - 40.0).abs() < 0.1);
        assert!((start(&checks[1]) - 57.0).abs() < 0.1);
        assert!((start(&checks[2]) - 143.0).abs() < 0.1);
        assert!((start(&checks[3]) - 149.0).abs() < 0.1);
    }

    #[test]
    fn suggestions_use_in_game_names_that_resolve_back() {
        let names = known_names();
        assert!(names.contains(&"Metabolic Boost"));
        assert!(!names.contains(&"zerglingmovementspeed"));
        assert_eq!(known_name("metabolic boost"), Some("zerglingmovementspeed"));
        assert_eq!(
            known_name("zerglingmovementspeed"),
            Some("zerglingmovementspeed")
        );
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

    fn command(seconds: f64, name: &'static str) -> ResearchCommand {
        ResearchCommand {
            at: GameLoop::from_seconds(seconds),
            name,
        }
    }

    #[test]
    fn research_starts_at_the_last_command_it_could_have_started_at() {
        // Blink takes 121 s; it finished at 4:54 after Chrono Boosts shortened it.
        let blink = build(&[(294.0, BuildStepKind::Researched, "BlinkTech")]);
        let commands = [
            // Too early to be this Blink: it would have taken longer than 121 s.
            command(150.0, "BlinkTech"),
            // A failed click, then the one that started it.
            command(180.0, "BlinkTech"),
            command(183.0, "BlinkTech"),
            command(183.0, "Charge"),
        ];
        let evidence = StartEvidence {
            research: commands.to_vec(),
            ..StartEvidence::default()
        };
        let start = step_start(&blink.steps[0], &evidence);
        assert_eq!(
            start,
            StepStart {
                seconds: GameLoop::from_seconds(183.0).as_seconds(),
                is_estimated: false
            }
        );

        // Without a command the finish less the research time is used.
        let early_only = StartEvidence {
            research: vec![command(150.0, "BlinkTech")],
            ..StartEvidence::default()
        };
        let estimated = step_start(&blink.steps[0], &early_only);
        assert!(estimated.is_estimated);
        assert!((estimated.seconds - 173.0).abs() < 0.1);
    }

    #[test]
    fn a_boosted_unit_started_later_than_its_plain_training_time() {
        // A 27 s Stalker from Gateway 5, finished at 3:00, boosted from 2:45 to 3:05: its last
        // 15 s did 22.5 s of work, so it started 4.5 s before 2:45.
        let gateway = UnitTag(5);
        let mut stalker = build(&[(180.0, BuildStepKind::Produced, "Stalker")]);
        stalker.steps[0].producer = Some(gateway);
        let boost = Period::new(GameLoop::from_seconds(165.0), GameLoop::from_seconds(185.0));
        let evidence = StartEvidence {
            boosts: HashMap::from([(gateway, vec![boost])]),
            ..StartEvidence::default()
        };
        let boosted = step_start(&stalker.steps[0], &evidence);
        assert!((boosted.seconds - 160.5).abs() < 0.1, "{boosted:?}");
        assert!(!boosted.is_estimated);

        let plain = step_start(&stalker.steps[0], &StartEvidence::default());
        assert!((plain.seconds - 153.0).abs() < 0.1, "{plain:?}");
    }

    #[test]
    fn gateways_train_twice_as_fast_after_warp_gate() {
        // A 27 s Zealot finished at 5:00; Warp Gate was done at 4:50, so its last 10 s did 20 s
        // of work and it started 7 s before 4:50.
        let mut zealot = build(&[(300.0, BuildStepKind::Produced, "Zealot")]);
        zealot.steps[0].producer = Some(UnitTag(7));
        let evidence = StartEvidence {
            warp_gate_done: Some(GameLoop::from_seconds(290.0)),
            ..StartEvidence::default()
        };
        let start = step_start(&zealot.steps[0], &evidence);
        assert!((start.seconds - 283.0).abs() < 0.1, "{start:?}");
    }
}
