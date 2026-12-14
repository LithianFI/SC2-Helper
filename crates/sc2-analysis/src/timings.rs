//! When key buildings were started, comparable across games.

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

#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeyTimings {
    /// Starting bases are not in the build, so the first base built is the second base.
    pub second_base: Option<GameLoop>,
    pub third_base: Option<GameLoop>,
    pub first_gas: Option<GameLoop>,
    /// Protoss only.
    pub cybernetics_core: Option<GameLoop>,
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
        first_gas: started(GAS_BUILDINGS, 0),
        cybernetics_core: started(&[CYBERNETICS_CORE], 0),
    }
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
            ],
            workers_built: 0,
        };
        assert_eq!(
            key_timings(&build),
            KeyTimings {
                second_base: Some(GameLoop(300)),
                third_base: Some(GameLoop(900)),
                first_gas: Some(GameLoop(200)),
                cybernetics_core: Some(GameLoop(400)),
            }
        );
    }
}
