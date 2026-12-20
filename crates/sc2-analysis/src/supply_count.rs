//! Supply used at any moment, counted from the player's units, for build orders ("14 Pylon").
//!
//! The replay's own supply count comes only every ~7 s, so this rebuilds it: each unit costs its
//! supply from when its production started until it left the game, at the cost of its type at the
//! time (cocoons and eggs change type when the morph starts, so a Ravager's extra supply counts from
//! then); see [`crate::unit_spans`].

use crate::build_check::StartEvidence;
use crate::unit_spans::{DRONE_STRUCTURES, UnitSpan, is_cancelled, unit_spans};
use sc2_model::{GAME_LOOPS_PER_SECOND, GameLoop, UnitLife};

/// Supply each unit type costs, by its replay name, including modes, cocoons and burrowed forms.
/// Types not listed (structures, Larva, Overlords, MULEs, Broodlings) cost none.
const SUPPLY_COSTS: &[(&str, f64)] = &[
    // Protoss
    ("Probe", 1.0),
    ("Zealot", 2.0),
    ("Stalker", 2.0),
    ("Sentry", 2.0),
    ("Adept", 2.0),
    ("HighTemplar", 2.0),
    ("DarkTemplar", 2.0),
    ("Archon", 4.0),
    ("Immortal", 4.0),
    ("Colossus", 6.0),
    ("Disruptor", 4.0),
    ("Observer", 1.0),
    ("ObserverSiegeMode", 1.0),
    ("WarpPrism", 2.0),
    ("WarpPrismPhasing", 2.0),
    ("Phoenix", 2.0),
    ("VoidRay", 4.0),
    ("Oracle", 3.0),
    ("Tempest", 5.0),
    ("Carrier", 6.0),
    ("Mothership", 8.0),
    // Terran
    ("SCV", 1.0),
    ("Marine", 1.0),
    ("Marauder", 2.0),
    ("Reaper", 1.0),
    ("Ghost", 2.0),
    ("Hellion", 2.0),
    ("HellionTank", 2.0),
    ("WidowMine", 2.0),
    ("WidowMineBurrowed", 2.0),
    ("SiegeTank", 3.0),
    ("SiegeTankSieged", 3.0),
    ("Cyclone", 3.0),
    ("Thor", 6.0),
    ("ThorAP", 6.0),
    ("VikingFighter", 2.0),
    ("VikingAssault", 2.0),
    ("Medivac", 2.0),
    ("Liberator", 3.0),
    ("LiberatorAG", 3.0),
    ("Raven", 2.0),
    ("Banshee", 3.0),
    ("Battlecruiser", 6.0),
    // Zerg
    ("Drone", 1.0),
    ("DroneBurrowed", 1.0),
    ("Queen", 2.0),
    ("QueenBurrowed", 2.0),
    ("Zergling", 0.5),
    ("ZerglingBurrowed", 0.5),
    ("BanelingCocoon", 0.5),
    ("Baneling", 0.5),
    ("BanelingBurrowed", 0.5),
    ("Roach", 2.0),
    ("RoachBurrowed", 2.0),
    ("RavagerCocoon", 3.0),
    ("Ravager", 3.0),
    ("RavagerBurrowed", 3.0),
    ("Hydralisk", 2.0),
    ("HydraliskBurrowed", 2.0),
    ("LurkerMPEgg", 3.0),
    ("LurkerMP", 3.0),
    ("LurkerMPBurrowed", 3.0),
    ("Infestor", 2.0),
    ("InfestorBurrowed", 2.0),
    ("SwarmHostMP", 3.0),
    ("SwarmHostBurrowedMP", 3.0),
    ("Ultralisk", 6.0),
    ("UltraliskBurrowed", 6.0),
    ("Mutalisk", 2.0),
    ("Corruptor", 2.0),
    ("BroodLordCocoon", 4.0),
    ("BroodLord", 4.0),
    ("Viper", 3.0),
];

/// Whether units of this type take supply (Overlords, Larva and the like don't).
pub(crate) fn costs_supply(unit_type: &str) -> bool {
    supply_cost(unit_type) > 0.0
}

fn supply_cost(unit_type: &str) -> f64 {
    SUPPLY_COSTS
        .iter()
        .find(|(name, _)| *name == unit_type)
        .map_or(0.0, |&(_, cost)| cost)
}

/// A player's supply used over time: the running total after each change, in time order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SupplyCount {
    totals: Vec<(GameLoop, f64)>,
}

impl SupplyCount {
    /// Supply used just before `at`, so a step's own unit is not in its count, rounded down as
    /// the game shows a lone Zergling.
    pub fn before(&self, at: GameLoop) -> u32 {
        let earlier = self.totals.partition_point(|(when, _)| *when < at);
        let used = earlier
            .checked_sub(1)
            .map_or(0.0, |last| self.totals[last].1);
        // Truncation is the intent: supply is shown in whole units.
        used.max(0.0).floor() as u32
    }

    /// As [`Self::before`], for a time in seconds that came from a game loop (step starts).
    pub fn before_seconds(&self, seconds: f64) -> u32 {
        // Rounded, not ceiled: the seconds are an exact loop and must not move past it.
        let at = (seconds * GAME_LOOPS_PER_SECOND).round().max(0.0);
        // Truncation is safe: `at` is a whole, non-negative loop count.
        self.before(GameLoop(at as u32))
    }

    /// The supply used from each change on, rounded down as [`Self::before`] does.
    pub fn steps(&self) -> impl Iterator<Item = (GameLoop, u32)> + '_ {
        // Truncation is the intent, as in `before`.
        self.totals
            .iter()
            .map(|&(at, used)| (at, used.max(0.0).floor() as u32))
    }
}

/// The supply `player_id` used over the game; `units` are the replay's.
pub fn supply_count(units: &[UnitLife], player_id: u8, evidence: &StartEvidence) -> SupplyCount {
    let mut changes: Vec<(GameLoop, f64)> = unit_spans(units, player_id, evidence)
        .iter()
        .flat_map(span_changes)
        .chain(
            units
                .iter()
                .filter(|unit| unit.owner == player_id)
                .flat_map(cancel_changes),
        )
        .collect();
    changes.sort_by_key(|(at, _)| *at);
    let totals = changes
        .into_iter()
        .scan(0.0, |used, (at, change)| {
            *used += change;
            Some((at, *used))
        })
        .collect();
    SupplyCount { totals }
}

/// When the unit began costing supply, changed its cost by morphing, and stopped.
fn span_changes(span: &UnitSpan) -> Vec<(GameLoop, f64)> {
    let mut changes = Vec::with_capacity(span.forms.len() + 1);
    let mut cost = 0.0;
    for (at, unit_type) in &span.forms {
        let new_cost = supply_cost(unit_type);
        changes.push((*at, new_cost - cost));
        cost = new_cost;
    }
    if let Some(ended) = span.ended_at {
        changes.push((ended, -cost));
    }
    changes.retain(|(_, change)| *change != 0.0);
    changes
}

/// A cancelled Drone-made structure gives its Drone back: the Drone stays in the replay
/// throughout, so its supply is freed and taken again here.
fn cancel_changes(unit: &UnitLife) -> Vec<(GameLoop, f64)> {
    if !DRONE_STRUCTURES.contains(&unit.unit_type.as_str()) || !is_cancelled(unit) {
        return Vec::new();
    }
    let drone = supply_cost("Drone");
    unit.died_at
        .map(|cancelled| vec![(unit.created_at, -drone), (cancelled, drone)])
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrono::work_start;
    use crate::period::Period;
    use crate::unit_spans::WORKER_SECONDS;
    use sc2_model::MapPoint;
    use sc2_model::UnitTag;
    use std::collections::HashMap;

    fn at(seconds: f64) -> GameLoop {
        GameLoop::from_seconds(seconds)
    }

    /// A unit that appeared at `created` (trained, or there from the start at 0).
    fn unit(tag: u32, unit_type: &str, created: f64, creator: Option<u32>) -> UnitLife {
        UnitLife {
            tag: UnitTag(tag),
            owner: 1,
            unit_type: unit_type.into(),
            position: MapPoint::default(),
            created_at: at(created),
            completed_at: Some(at(created)),
            died_at: None,
            killed_by: None,
            killer: None,
            creator: creator.map(UnitTag),
            type_changes: vec![],
        }
    }

    /// A structure or warp-in begun at `started`, finished at `finished` if it did.
    fn started(tag: u32, unit_type: &str, started: f64, finished: Option<f64>) -> UnitLife {
        UnitLife {
            completed_at: finished.map(at),
            ..unit(tag, unit_type, started, None)
        }
    }

    fn died(unit: UnitLife, seconds: f64, killed_by: Option<u8>) -> UnitLife {
        UnitLife {
            died_at: Some(at(seconds)),
            killed_by,
            ..unit
        }
    }

    fn count(units: &[UnitLife]) -> SupplyCount {
        supply_count(units, 1, &StartEvidence::default())
    }

    #[test]
    fn trained_units_count_from_when_training_started_and_not_at_the_start() {
        let units = [
            unit(1, "Probe", 0.0, None),
            unit(2, "Nexus", 0.0, None),
            unit(3, "Probe", 30.0, Some(2)),
            unit(4, "Pylon", 0.0, None),
        ];
        let supply = count(&units);
        // Training took ~12 s, so the Probe counts from ~18 s.
        assert_eq!(supply.before(at(17.0)), 1);
        assert_eq!(supply.before(at(19.0)), 2);
        // A step's own unit is not in its count.
        assert_eq!(
            supply.before(work_start(at(30.0), WORKER_SECONDS, &[], None)),
            1
        );
    }

    #[test]
    fn chrono_boost_shortens_training() {
        let units = [unit(2, "Nexus", 0.0, None), unit(3, "Probe", 30.0, Some(2))];
        let evidence = StartEvidence {
            boosts: HashMap::from([(UnitTag(2), vec![Period::new(at(10.0), at(40.0))])]),
            ..StartEvidence::default()
        };
        let supply = supply_count(&units, 1, &evidence);
        // 12 s of work at 1.5× speed took 8 s.
        assert_eq!(supply.before(at(21.0)), 0);
        assert_eq!(supply.before(at(23.0)), 1);
    }

    #[test]
    fn warp_ins_count_from_their_start_and_deaths_free_supply() {
        let units = [died(
            started(1, "Stalker", 100.0, Some(105.0)),
            200.0,
            Some(2),
        )];
        let supply = count(&units);
        assert_eq!(supply.before(at(99.0)), 0);
        assert_eq!(supply.before(at(101.0)), 2);
        assert_eq!(supply.before(at(201.0)), 0);
    }

    #[test]
    fn morphs_change_the_cost_when_they_start() {
        let roach = UnitLife {
            type_changes: vec![
                (at(100.0), "RavagerCocoon".into()),
                (at(109.0), "Ravager".into()),
            ],
            ..unit(1, "Roach", 50.0, Some(9))
        };
        let supply = count(&[roach]);
        assert_eq!(supply.before(at(99.0)), 2);
        assert_eq!(supply.before(at(101.0)), 3);
    }

    #[test]
    fn a_drone_stops_counting_when_its_structure_is_placed() {
        // The replay keeps the Drone until the Spawning Pool finishes, a loop later.
        let pool = started(2, "SpawningPool", 60.0, Some(106.0));
        let drone = UnitLife {
            died_at: Some(GameLoop(at(106.0).0 + 1)),
            ..unit(1, "Drone", 0.0, None)
        };
        let supply = count(&[drone, pool]);
        // At the placement itself the Drone still counts: Zerg players read "13 Pool", the
        // supply they had when they started it.
        assert_eq!(supply.before(at(60.0)), 1);
        assert_eq!(supply.before(GameLoop(at(60.0).0 + 1)), 0);
    }

    #[test]
    fn a_cancelled_structure_gives_its_drone_back() {
        let extractor = died(started(2, "Extractor", 30.0, None), 40.0, Some(1));
        let supply = count(&[unit(1, "Drone", 0.0, None), extractor]);
        assert_eq!(supply.before(at(35.0)), 0);
        assert_eq!(supply.before(at(41.0)), 1);
    }

    #[test]
    fn hallucinations_and_half_supply_round_as_the_game_shows() {
        let units = [
            unit(1, "Sentry", 0.0, None),
            unit(2, "Phoenix", 50.0, Some(1)),
            unit(3, "Zergling", 50.0, Some(9)),
        ];
        // Sentry 2 + one Zergling 0.5, rounded down; the hallucinated Phoenix costs nothing.
        assert_eq!(count(&units).before(at(60.0)), 2);
    }

    #[test]
    fn seconds_from_a_loop_map_back_to_that_loop() {
        let supply = count(&[started(1, "Zealot", 100.0, Some(127.0))]);
        let start = at(100.0).as_seconds();
        assert_eq!(supply.before_seconds(start), 0);
        assert_eq!(supply.before_seconds(start + 0.1), 2);
    }
}
