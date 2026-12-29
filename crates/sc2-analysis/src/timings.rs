//! When key buildings and upgrades were started, comparable across games.

use crate::build_check::{StartEvidence, step_start};
use sc2_model::{BuildStepKind, GameLoop, PlayerBuild};

const BASES: &[&str] = &["Nexus", "CommandCenter", "Hatchery"];
const GAS_BUILDINGS: &[&str] = &[
    "Assimilator",
    "AssimilatorRich",
    "Refinery",
    "RefineryRich",
    "Extractor",
    "ExtractorRich",
];
const CYBERNETICS_CORE: &str = "CyberneticsCore";
/// Combat upgrades are named like `ProtossGroundWeaponsLevel1`, `ZergFlyerArmorsLevel2`.
const COMBAT_UPGRADE_KINDS: &[&str] = &["Weapons", "Armors", "Shields"];
const UPGRADE_LEVEL_PREFIX: &str = "Level";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeyTimings {
    /// Starting bases are not in the build, so the first base built is the second base.
    pub second_base: Option<GameLoop>,
    pub third_base: Option<GameLoop>,
    pub fourth_base: Option<GameLoop>,
    pub first_gas: Option<GameLoop>,
    /// Protoss only.
    pub cybernetics_core: Option<GameLoop>,
    /// When the armies first fought (the same for every player of the game).
    pub first_fight: Option<GameLoop>,
    /// Starts of the first level 1 and the first level 2 weapons, armor or shields upgrade.
    pub first_upgrade: Option<GameLoop>,
    pub second_level_upgrade: Option<GameLoop>,
}

pub fn key_timings(build: &PlayerBuild) -> KeyTimings {
    let started = |names: &[&str], nth: usize| -> Option<GameLoop> {
        build
            .steps
            .iter()
            .filter(|step| {
                step.kind == BuildStepKind::Started && names.contains(&step.name.as_str())
            })
            .nth(nth)
            .map(|step| step.at)
    };
    KeyTimings {
        second_base: started(BASES, 0),
        third_base: started(BASES, 1),
        fourth_base: started(BASES, 2),
        first_gas: started(GAS_BUILDINGS, 0),
        cybernetics_core: started(&[CYBERNETICS_CORE], 0),
        ..KeyTimings::default()
    }
}

/// Starts of the first level 1 and level 2 combat upgrades: from the research command where the
/// game build's ability ids are known, else worked back from the finish.
pub fn upgrade_starts(
    build: &PlayerBuild,
    evidence: &StartEvidence,
) -> (Option<GameLoop>, Option<GameLoop>) {
    let first_start = |level: u8| {
        build
            .steps
            .iter()
            .filter(|step| step.kind == BuildStepKind::Researched)
            .filter(|step| combat_upgrade_level(&step.name) == Some(level))
            .map(|step| GameLoop::from_seconds(step_start(step, evidence).seconds))
            .min()
    };
    (first_start(1), first_start(2))
}

/// The level of a combat upgrade ("ProtossGroundWeaponsLevel2" → 2); `None` for other research.
pub(crate) fn combat_upgrade_level(name: &str) -> Option<u8> {
    let (kind, level) = name.rsplit_once(UPGRADE_LEVEL_PREFIX)?;
    if !COMBAT_UPGRADE_KINDS.iter().any(|part| kind.ends_with(part)) {
        return None;
    }
    level.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::BuildStep;

    fn step(at: u32, name: &str) -> BuildStep {
        BuildStep {
            at: GameLoop(at),
            kind: BuildStepKind::Started,
            name: name.to_owned(),
            producer: None,
        }
    }

    #[test]
    fn finds_bases_gas_and_core() {
        let build = PlayerBuild {
            player_id: 1,
            steps: vec![
                step(100, "Pylon"),
                step(200, "AssimilatorRich"),
                step(300, "Nexus"),
                step(400, "CyberneticsCore"),
                step(900, "Nexus"),
                step(1500, "Nexus"),
            ],
            workers_built: 0,
        };
        assert_eq!(
            key_timings(&build),
            KeyTimings {
                second_base: Some(GameLoop(300)),
                third_base: Some(GameLoop(900)),
                fourth_base: Some(GameLoop(1500)),
                first_gas: Some(GameLoop(200)),
                cybernetics_core: Some(GameLoop(400)),
                ..KeyTimings::default()
            }
        );
    }

    #[test]
    fn first_level_one_and_two_combat_upgrades() {
        let researched = |seconds: f64, name: &str| BuildStep {
            at: GameLoop::from_seconds(seconds),
            kind: BuildStepKind::Researched,
            name: name.to_owned(),
            producer: None,
        };
        let build = PlayerBuild {
            player_id: 1,
            steps: vec![
                researched(300.0, "WarpGateResearch"),
                researched(500.0, "ProtossGroundArmorsLevel1"),
                researched(480.0, "ProtossGroundWeaponsLevel1"),
                researched(800.0, "ProtossGroundWeaponsLevel2"),
            ],
            workers_built: 0,
        };
        let (first, second) = upgrade_starts(&build, &StartEvidence::default());
        // No research commands: finish less research time (121 s, 145 s).
        assert_eq!(first, Some(GameLoop::from_seconds(359.0)));
        assert_eq!(second, Some(GameLoop::from_seconds(655.0)));
        assert_eq!(combat_upgrade_level("ZergFlyerArmorsLevel3"), Some(3));
        assert_eq!(combat_upgrade_level("TerranBuildingArmor"), None);
    }
}
