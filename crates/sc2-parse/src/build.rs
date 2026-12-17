//! Extracts each player's build order from tracker events.

use s2protocol::tracker_events::{ReplayTrackerEvent, TrackerEvent};
use sc2_model::{BuildStep, BuildStepKind, GameLoop, PlayerBuild, UnitTag};
use std::collections::{BTreeMap, HashMap, HashSet};

const WORKERS: &[&str] = &["Probe", "SCV", "Drone"];

/// Units that appear as side effects of abilities or spawning, not as build decisions.
const NOISE_UNITS: &[&str] = &[
    "Larva",
    "Egg",
    "BanelingCocoon",
    "BroodLordCocoon",
    "RavagerCocoon",
    "LurkerMPEgg",
    "OverlordCocoon",
    "TransportOverlordCocoon",
    "Broodling",
    "BroodlingEscort",
    "LocustMP",
    "LocustMPFlying",
    "CreepTumor",
    "CreepTumorQueen",
    "CreepTumorBurrowed",
    "AdeptPhaseShift",
    "Interceptor",
    "MULE",
    "AutoTurret",
    "PointDefenseDrone",
    "KD8Charge",
    "Changeling",
    "ChangelingMarine",
    "ChangelingMarineShield",
    "ChangelingZealot",
    "ChangelingZergling",
    "ChangelingZerglingWings",
    "ParasiticBombDummy",
    "DisruptorPhased",
    "InvisibleTargetDummy",
    "ForceField",
];

/// Prefix of the creator ability of a Sentry's hallucinations (`HallucinationPhoenix`): units that
/// cost nothing and expire, so not part of the build.
const HALLUCINATION_ABILITY_PREFIX: &str = "Hallucination";

/// Morphs that are build decisions, as `(from, into)`: the step is recorded when the
/// unit turns into `into`, which is when the morph finishes. Requiring `from` leaves out
/// lift-offs, landings, sieging and the like (`OverseerSiegeMode` → `Overseer`).
const MORPHS: &[(&str, &str)] = &[
    ("CommandCenter", "OrbitalCommand"),
    ("CommandCenter", "PlanetaryFortress"),
    ("Hatchery", "Lair"),
    ("Lair", "Hive"),
    ("Spire", "GreaterSpire"),
    ("BanelingCocoon", "Baneling"),
    ("RavagerCocoon", "Ravager"),
    ("LurkerMPEgg", "LurkerMP"),
    ("BroodLordCocoon", "BroodLord"),
    ("OverlordCocoon", "Overseer"),
];

/// Cosmetic "upgrades" every player gets (sprays, rewards).
const COSMETIC_UPGRADE_PREFIXES: &[&str] = &["Spray", "Reward", "GameHeart"];

pub fn player_builds(tracker: &[TrackerEvent]) -> Vec<PlayerBuild> {
    let mut builds: BTreeMap<u8, PlayerBuild> = BTreeMap::new();
    let mut units = UnitTypes::default();
    let mut unfinished = Unfinished::default();
    let mut now: u32 = 0;
    for event in tracker {
        now += event.delta;
        let morph = units.track(&event.event);
        unfinished.track(&event.event);
        // Units present at loop 0 are the starting units, not part of the build.
        if now == 0 {
            continue;
        }
        let Some((player_id, step)) = morph.or_else(|| classify(&event.event)) else {
            continue;
        };
        let build = builds.entry(player_id).or_insert_with(|| PlayerBuild {
            player_id,
            steps: Vec::new(),
            workers_built: 0,
        });
        match step {
            Classified::Worker => build.workers_built += 1,
            Classified::Step(kind, name) => {
                unfinished.started(&event.event, player_id, build.steps.len());
                build.steps.push(BuildStep {
                    at: GameLoop(now),
                    kind,
                    name: name.to_owned(),
                    producer: producer(&event.event),
                });
            }
        }
    }
    unfinished.remove_cancelled(&mut builds);
    // Player 0 is the neutral player (rocks, minerals).
    builds
        .into_values()
        .filter(|build| build.player_id != 0)
        .collect()
}

/// Started steps whose structure (or warp-in) isn't finished yet, so a cancel can take the step
/// back out: the extractor trick's Extractor would otherwise be the first gas at 0:14.
#[derive(Default)]
struct Unfinished {
    /// Unit tag → (player, index of its step in that player's build).
    by_tag: HashMap<(u32, u32), (u8, usize)>,
    cancelled: HashSet<(u8, usize)>,
}

impl Unfinished {
    fn started(&mut self, event: &ReplayTrackerEvent, player_id: u8, step_index: usize) {
        if let ReplayTrackerEvent::UnitInit(unit) = event {
            let tag = (unit.unit_tag_index, unit.unit_tag_recycle);
            self.by_tag.insert(tag, (player_id, step_index));
        }
    }

    fn track(&mut self, event: &ReplayTrackerEvent) {
        match event {
            ReplayTrackerEvent::UnitDone(unit) => {
                self.by_tag
                    .remove(&(unit.unit_tag_index, unit.unit_tag_recycle));
            }
            ReplayTrackerEvent::UnitDied(unit) => {
                let step = self
                    .by_tag
                    .remove(&(unit.unit_tag_index, unit.unit_tag_recycle));
                // Gone before it finished, "killed" by its owner (or no one): cancelled. Replays
                // record a cancel as the owner's kill. Destroyed by the enemy while building, it
                // stays, as it was really started.
                if let Some(step) = step
                    && unit.killer_player_id.is_none_or(|killer| killer == step.0)
                {
                    self.cancelled.insert(step);
                }
            }
            _ => {}
        }
    }

    fn remove_cancelled(&self, builds: &mut BTreeMap<u8, PlayerBuild>) {
        for build in builds.values_mut() {
            let mut index = 0;
            build.steps.retain(|_| {
                let is_kept = !self.cancelled.contains(&(build.player_id, index));
                index += 1;
                is_kept
            });
        }
    }
}

/// Each unit's owner and current type by tag, since type changes carry neither.
#[derive(Default)]
struct UnitTypes {
    by_tag: HashMap<(u32, u32), (u8, String)>,
}

impl UnitTypes {
    /// Records the event's unit; a finished morph from [`MORPHS`] comes back as a step.
    fn track(&mut self, event: &ReplayTrackerEvent) -> Option<(u8, Classified<'static>)> {
        match event {
            ReplayTrackerEvent::UnitInit(unit) => {
                let tag = (unit.unit_tag_index, unit.unit_tag_recycle);
                let entry = (unit.control_player_id, unit.unit_type_name.clone());
                self.by_tag.insert(tag, entry);
                None
            }
            ReplayTrackerEvent::UnitBorn(unit) => {
                let tag = (unit.unit_tag_index, unit.unit_tag_recycle);
                let entry = (unit.control_player_id, unit.unit_type_name.clone());
                self.by_tag.insert(tag, entry);
                None
            }
            ReplayTrackerEvent::UnitTypeChange(change) => {
                let tag = (change.unit_tag_index, change.unit_tag_recycle);
                let (owner, previous) = self.by_tag.get_mut(&tag)?;
                let morph = MORPHS
                    .iter()
                    .find(|(from, into)| {
                        *from == previous.as_str() && *into == change.unit_type_name
                    })
                    .map(|(_, into)| (*owner, Classified::Step(BuildStepKind::Produced, into)));
                previous.clone_from(&change.unit_type_name);
                morph
            }
            _ => None,
        }
    }
}

enum Classified<'a> {
    Worker,
    Step(BuildStepKind, &'a str),
}

fn classify(event: &ReplayTrackerEvent) -> Option<(u8, Classified<'_>)> {
    match event {
        ReplayTrackerEvent::UnitInit(unit) => Some((
            unit.control_player_id,
            unit_step(BuildStepKind::Started, &unit.unit_type_name)?,
        )),
        ReplayTrackerEvent::UnitBorn(unit)
            if is_hallucination(unit.creator_ability_name.as_deref()) =>
        {
            None
        }
        ReplayTrackerEvent::UnitBorn(unit) => Some((
            unit.control_player_id,
            unit_step(BuildStepKind::Produced, &unit.unit_type_name)?,
        )),
        ReplayTrackerEvent::Upgrade(upgrade) if !is_cosmetic(&upgrade.upgrade_type_name) => Some((
            upgrade.player_id,
            Classified::Step(BuildStepKind::Researched, &upgrade.upgrade_type_name),
        )),
        _ => None,
    }
}

fn unit_step(kind: BuildStepKind, unit_type: &str) -> Option<Classified<'_>> {
    if WORKERS.contains(&unit_type) {
        return Some(Classified::Worker);
    }
    if NOISE_UNITS.contains(&unit_type) {
        return None;
    }
    Some(Classified::Step(kind, unit_type))
}

/// The building that trained a unit; morphs and structures have none.
fn producer(event: &ReplayTrackerEvent) -> Option<UnitTag> {
    let ReplayTrackerEvent::UnitBorn(unit) = event else {
        return None;
    };
    unit.creator_unit_tag_index
        .zip(unit.creator_unit_tag_recycle)
        .map(|(index, recycle)| UnitTag::from_parts(index, recycle))
}

fn is_hallucination(creator_ability: Option<&str>) -> bool {
    creator_ability.is_some_and(|ability| ability.starts_with(HALLUCINATION_ABILITY_PREFIX))
}

fn is_cosmetic(upgrade: &str) -> bool {
    COSMETIC_UPGRADE_PREFIXES
        .iter()
        .any(|prefix| upgrade.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use s2protocol::tracker_events::{
        UnitBornEvent, UnitDiedEvent, UnitDoneEvent, UnitInitEvent, UnitTypeChangeEvent,
        UpgradeEvent,
    };

    fn born(delta: u32, player: u8, unit: &str) -> TrackerEvent {
        TrackerEvent {
            delta,
            event: ReplayTrackerEvent::UnitBorn(UnitBornEvent {
                unit_tag_index: 0,
                unit_tag_recycle: 0,
                unit_type_name: unit.into(),
                control_player_id: player,
                upkeep_player_id: player,
                x: 0,
                y: 0,
                creator_unit_tag_index: None,
                creator_unit_tag_recycle: None,
                creator_ability_name: None,
            }),
        }
    }

    fn init(delta: u32, player: u8, unit: &str) -> TrackerEvent {
        TrackerEvent {
            delta,
            event: ReplayTrackerEvent::UnitInit(UnitInitEvent {
                unit_tag_index: 0,
                unit_tag_recycle: 0,
                unit_type_name: unit.into(),
                control_player_id: player,
                upkeep_player_id: player,
                x: 0,
                y: 0,
            }),
        }
    }

    fn upgrade(delta: u32, player: u8, name: &str) -> TrackerEvent {
        TrackerEvent {
            delta,
            event: ReplayTrackerEvent::Upgrade(UpgradeEvent {
                player_id: player,
                player_name: None,
                upgrade_type_name: name.into(),
                count: 1,
            }),
        }
    }

    #[test]
    fn builds_ordered_steps_per_player_with_cumulative_time() {
        let events = vec![
            born(0, 1, "Nexus"),
            born(0, 1, "Probe"),
            born(300, 1, "Probe"),
            init(148, 1, "Pylon"),
            upgrade(10, 1, "SprayProtoss"),
            init(10, 2, "Hatchery"),
            born(500, 1, "AdeptPhaseShift"),
            born(10, 1, "Adept"),
            upgrade(10, 1, "WarpGateResearch"),
        ];
        let builds = player_builds(&events);
        assert_eq!(builds.len(), 2);

        let protoss = &builds[0];
        assert_eq!(protoss.workers_built, 1, "loop-0 probe is a starting unit");
        let steps: Vec<(u32, BuildStepKind, &str)> = protoss
            .steps
            .iter()
            .map(|step| (step.at.0, step.kind, step.name.as_str()))
            .collect();
        assert_eq!(
            steps,
            vec![
                (448, BuildStepKind::Started, "Pylon"),
                (978, BuildStepKind::Produced, "Adept"),
                (988, BuildStepKind::Researched, "WarpGateResearch"),
            ]
        );
        assert_eq!(builds[1].steps[0].name, "Hatchery");
    }

    fn changed(delta: u32, index: u32, unit: &str) -> TrackerEvent {
        TrackerEvent {
            delta,
            event: ReplayTrackerEvent::UnitTypeChange(UnitTypeChangeEvent {
                unit_tag_index: index,
                unit_tag_recycle: 1,
                unit_type_name: unit.into(),
            }),
        }
    }

    fn init_tagged(delta: u32, index: u32, player: u8, unit: &str) -> TrackerEvent {
        let mut event = init(delta, player, unit);
        if let ReplayTrackerEvent::UnitInit(unit) = &mut event.event {
            unit.unit_tag_index = index;
            unit.unit_tag_recycle = 1;
        }
        event
    }

    fn done(delta: u32, index: u32) -> TrackerEvent {
        TrackerEvent {
            delta,
            event: ReplayTrackerEvent::UnitDone(UnitDoneEvent {
                unit_tag_index: index,
                unit_tag_recycle: 1,
            }),
        }
    }

    fn died(delta: u32, index: u32, killer: Option<u8>) -> TrackerEvent {
        TrackerEvent {
            delta,
            event: ReplayTrackerEvent::UnitDied(UnitDiedEvent {
                unit_tag_index: index,
                unit_tag_recycle: 1,
                killer_player_id: killer,
                x: 0,
                y: 0,
                killer_unit_tag_index: None,
                killer_unit_tag_recycle: None,
                cause: Default::default(),
            }),
        }
    }

    #[test]
    fn cancelled_structures_are_not_steps() {
        let events = vec![
            born(0, 1, "Hatchery"),
            // The extractor trick: started and cancelled before it finishes.
            init_tagged(314, 1, 1, "Extractor"),
            died(50, 1, Some(1)),
            init_tagged(700, 2, 1, "Hatchery"),
            init_tagged(300, 3, 1, "Extractor"),
            // Destroyed while building: still started.
            init_tagged(100, 4, 1, "SpawningPool"),
            died(200, 4, Some(2)),
            done(500, 3),
            // Finished, then gone without a killer: not a cancel.
            died(100, 3, None),
        ];
        let builds = player_builds(&events);
        let steps: Vec<_> = builds[0]
            .steps
            .iter()
            .map(|step| (step.at.0, step.name.as_str()))
            .collect();
        assert_eq!(
            steps,
            [
                (1064, "Hatchery"),
                (1364, "Extractor"),
                (1464, "SpawningPool")
            ]
        );
    }

    #[test]
    fn finished_morphs_are_steps_but_lift_offs_are_not() {
        let events = vec![
            init_tagged(10, 7, 2, "CommandCenter"),
            changed(1600, 7, "CommandCenterFlying"),
            changed(100, 7, "CommandCenter"),
            changed(600, 7, "OrbitalCommand"),
            changed(100, 7, "OrbitalCommandFlying"),
            changed(100, 7, "OrbitalCommand"),
            // A type change for a unit never seen is ignored.
            changed(10, 99, "Lair"),
        ];
        let builds = player_builds(&events);
        let steps: Vec<(u32, BuildStepKind, &str)> = builds[0]
            .steps
            .iter()
            .map(|step| (step.at.0, step.kind, step.name.as_str()))
            .collect();
        assert_eq!(
            steps,
            vec![
                (10, BuildStepKind::Started, "CommandCenter"),
                (2310, BuildStepKind::Produced, "OrbitalCommand"),
            ]
        );
    }

    fn born_by(delta: u32, player: u8, unit: &str, ability: &str) -> TrackerEvent {
        let mut event = born(delta, player, unit);
        if let ReplayTrackerEvent::UnitBorn(born) = &mut event.event {
            born.creator_ability_name = Some(ability.into());
        }
        event
    }

    #[test]
    fn hallucinations_and_force_fields_are_not_steps() {
        let events = vec![
            born_by(100, 1, "Phoenix", "HallucinationPhoenix"),
            born_by(10, 1, "Probe", "HallucinationProbe"),
            born_by(10, 1, "ForceField", "ForceField"),
            born_by(10, 1, "Phoenix", "StargateTrain"),
        ];
        let builds = player_builds(&events);
        assert_eq!(builds[0].workers_built, 0);
        let names: Vec<&str> = builds[0]
            .steps
            .iter()
            .map(|step| step.name.as_str())
            .collect();
        assert_eq!(names, vec!["Phoenix"]);
    }

    #[test]
    fn neutral_player_is_dropped() {
        let builds = player_builds(&[born(5, 0, "MineralField")]);
        assert!(builds.is_empty());
    }
}
