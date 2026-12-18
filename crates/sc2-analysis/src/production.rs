//! Army production idle: time production buildings could have been making units while the
//! player had the money to, and weren't.
//!
//! Each building is a set of queues ("slots"): one, or two with a Reactor attached. A unit's
//! training is reconstructed backwards from its birth, as for workers, faster under Chrono
//! Boost and in Gateways once Warp Gate is done. Warp Gates don't record which gate warped a
//! unit in, so each warp-in is charged to a gate that was ready, which then cools down for
//! that unit's warp-in cooldown; the idle total doesn't depend on which gate it was.
//!
//! Only counted while the player could spend: at least `CAN_SPEND_MINERALS` banked, not
//! supply blocked (its own metric) and not maxed. Zerg has no production buildings; larvae
//! model it.

use crate::build_times::build_seconds;
use crate::chrono::{boosted_windows, type_at, work_start};
use crate::period::{Period, intersect, merge, subtract};
use crate::supply::while_snapshot;
use crate::worker_production::available;
use sc2_model::{Command, GameLoop, StatsSnapshot, UnitLife, UnitTag};
use std::collections::HashMap;

/// Buildings whose units record the building that made them.
const TRAINING_BUILDINGS: &[&str] = &[
    "Gateway",
    "RoboticsFacility",
    "Stargate",
    "Barracks",
    "Factory",
    "Starport",
];
const GATEWAY: &str = "Gateway";
const WARP_GATE: &str = "WarpGate";
/// Game seconds a Gateway takes to become a Warp Gate; it can't train meanwhile.
const WARP_GATE_MORPH_SECONDS: f64 = 7.0;
/// Seconds a Warp Gate can't warp in again after starting a warp-in, by unit.
const WARP_IN_COOLDOWNS: &[(&str, f64)] = &[
    ("Zealot", 20.0),
    ("Adept", 20.0),
    ("Stalker", 23.0),
    ("Sentry", 23.0),
    ("HighTemplar", 32.0),
    ("DarkTemplar", 32.0),
];
/// Cooldowns round up to whole loops, so a gate warping again right as it's ready can look a
/// loop early.
const COOLDOWN_SLACK_LOOPS: u32 = 2;
const REACTOR: &str = "Reactor";
const TECH_LAB: &str = "TechLab";
/// An add-on sits this many map cells right of its building ("Barracks" at x, its Reactor at
/// x + 3), allowing for rounding.
const ADDON_OFFSET_X: i32 = 3;
const ADDON_POSITION_TOLERANCE: i32 = 1;
/// A building landing on an add-on and the add-on changing type happen on the same loop;
/// a couple of loops of slack.
const LANDING_TOLERANCE_LOOPS: u32 = 2;
/// Below this bank, idle production is a lack of money, not of attention. Enough for any
/// Gateway or Barracks unit.
const CAN_SPEND_MINERALS: i32 = 150;
/// At this supply nothing more can be made.
const MAXED_SUPPLY: i32 = 190;
/// Gaps shorter than this come from rounding in the reconstruction, not from the player.
const MIN_IDLE_SECONDS: f64 = 0.5;
/// Shorter stretches of mostly idle production are the moment between two warp-ins.
const MIN_MOSTLY_IDLE_SECONDS: f64 = 3.0;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProductionUsage {
    /// Per queue, so they may overlap each other: time it was idle while the player could spend.
    pub idle: Vec<Period>,
    /// Per queue: time it could produce while the player could spend.
    pub possible: Vec<Period>,
    /// Warp-ins with no Warp Gate ready for them; non-zero means the cooldowns are off.
    pub unplaced_warp_ins: u32,
}

pub struct ProductionInputs<'a> {
    pub player_id: u8,
    pub units: &'a [UnitLife],
    /// Protoss Chrono Boosts; empty for Terran.
    pub chrono_casts: &'a [&'a Command],
    pub warp_gate_done: Option<GameLoop>,
    pub snapshots: &'a [&'a StatsSnapshot],
    pub supply_blocks: &'a [Period],
    pub game_end: GameLoop,
}

/// One production queue: when it could work, and when it did.
#[derive(Default)]
struct Slot {
    available: Vec<Period>,
    busy: Vec<Period>,
}

pub fn production_usage(inputs: &ProductionInputs<'_>) -> ProductionUsage {
    let own: Vec<&UnitLife> = inputs
        .units
        .iter()
        .filter(|unit| unit.owner == inputs.player_id)
        .collect();
    let mut slots = training_slots(&own, inputs);
    let (warp_slots, unplaced_warp_ins) = warp_gate_slots(&own, inputs.game_end);
    slots.extend(warp_slots);

    let can_spend = can_spend(inputs.snapshots, inputs.supply_blocks, inputs.game_end);
    let mut usage = ProductionUsage {
        unplaced_warp_ins,
        ..ProductionUsage::default()
    };
    for slot in slots {
        let possible = intersect(&merge(slot.available), &can_spend);
        usage.idle.extend(
            subtract(&possible, &merge(slot.busy))
                .into_iter()
                .filter(|gap| gap.seconds() >= MIN_IDLE_SECONDS),
        );
        usage.possible.extend(possible);
    }
    usage.idle.sort_by_key(|period| period.start);
    usage
}

impl ProductionUsage {
    /// When at least half of the queues that could produce were idle. With many Gateways one
    /// idle queue is nearly always there; half of them is a pattern worth seeing.
    pub fn mostly_idle(&self) -> Vec<Period> {
        let mut changes: Vec<(GameLoop, i32, i32)> = Vec::new();
        for period in &self.idle {
            changes.push((period.start, 1, 0));
            changes.push((period.end, -1, 0));
        }
        for period in &self.possible {
            changes.push((period.start, 0, 1));
            changes.push((period.end, 0, -1));
        }
        changes.sort_by_key(|(at, _, _)| *at);
        let (mut idle, mut possible) = (0, 0);
        let mut result = Vec::new();
        for (index, (at, idle_change, possible_change)) in changes.iter().enumerate() {
            idle += idle_change;
            possible += possible_change;
            let Some((next, _, _)) = changes.get(index + 1) else {
                break;
            };
            if next > at && possible > 0 && idle * 2 >= possible {
                result.push(Period::new(*at, *next));
            }
        }
        merge(result)
            .into_iter()
            .filter(|period| period.seconds() >= MIN_MOSTLY_IDLE_SECONDS)
            .collect()
    }
}

/// When the player had the money to make something and the supply to make it with.
fn can_spend(
    snapshots: &[&StatsSnapshot],
    supply_blocks: &[Period],
    game_end: GameLoop,
) -> Vec<Period> {
    let banked = while_snapshot(snapshots, game_end, |snapshot| {
        snapshot.minerals >= CAN_SPEND_MINERALS && snapshot.supply_used < MAXED_SUPPLY
    });
    subtract(&banked, &merge(supply_blocks.to_vec()))
}

/// Queues of buildings that train units (Gateways until they become Warp Gates).
fn training_slots(own: &[&UnitLife], inputs: &ProductionInputs<'_>) -> Vec<Slot> {
    let boosted = boosted_windows(inputs.chrono_casts);
    let addons = addon_periods(own, inputs.game_end);
    let mut trained: HashMap<UnitTag, Vec<&UnitLife>> = HashMap::new();
    for unit in own {
        if let Some(creator) = unit.creator {
            trained.entry(creator).or_default().push(unit);
        }
    }

    let mut slots = Vec::new();
    for building in own
        .iter()
        .filter(|unit| TRAINING_BUILDINGS.contains(&unit.unit_type.as_str()))
    {
        let addon = addons.get(&building.tag);
        let available = subtract(
            &training_time(building, inputs.game_end),
            &merge(
                addon
                    .map(|addon| addon.building.clone())
                    .unwrap_or_default(),
            ),
        );
        let chrono = merge(boosted.get(&building.tag).cloned().unwrap_or_default());
        let doubled_from = (building.unit_type == GATEWAY)
            .then_some(inputs.warp_gate_done)
            .flatten();
        let busy: Vec<Period> = trained
            .get(&building.tag)
            .into_iter()
            .flatten()
            .filter_map(|unit| {
                let seconds = build_seconds(&unit.unit_type)?;
                let start = work_start(unit.created_at, seconds, &chrono, doubled_from);
                Some(Period::new(start, unit.created_at))
            })
            .collect();
        let reactor = merge(addon.map(|addon| addon.reactor.clone()).unwrap_or_default());
        slots.extend(split_into_slots(available, &reactor, busy));
    }
    slots
}

/// When the building could train as itself: `available` (not flying), and for a Gateway only
/// until it starts becoming a Warp Gate.
fn training_time(building: &UnitLife, game_end: GameLoop) -> Vec<Period> {
    let available = available(building, game_end);
    if building.unit_type != GATEWAY {
        return available;
    }
    let morphs: Vec<Period> = building
        .type_changes
        .iter()
        .filter(|(_, unit_type)| unit_type == WARP_GATE)
        .map(|(at, _)| {
            let start =
                GameLoop(at.0.saturating_sub(GameLoop::from_seconds(WARP_GATE_MORPH_SECONDS).0));
            Period::new(start, game_end)
        })
        .collect();
    subtract(&available, &merge(morphs))
}

/// The first queue, and a second one while a Reactor is attached. Each training goes to the
/// first queue free for it.
fn split_into_slots(
    available: Vec<Period>,
    reactor: &[Period],
    mut busy: Vec<Period>,
) -> Vec<Slot> {
    busy.sort_by_key(|period| period.start);
    let mut first = Slot {
        available: available.clone(),
        ..Slot::default()
    };
    let mut second = Slot {
        available: intersect(&available, reactor),
        ..Slot::default()
    };
    for period in busy {
        let first_free = first
            .busy
            .last()
            .is_none_or(|last| last.end <= period.start);
        if first_free || second.available.is_empty() {
            first.busy.push(period);
        } else {
            second.busy.push(period);
        }
    }
    vec![first, second]
}

/// Per building: when it was building an add-on (can't train), and when a Reactor was
/// attached to it.
#[derive(Default)]
struct AddonPeriods {
    building: Vec<Period>,
    reactor: Vec<Period>,
}

fn addon_periods(own: &[&UnitLife], game_end: GameLoop) -> HashMap<UnitTag, AddonPeriods> {
    let mut by_building: HashMap<UnitTag, AddonPeriods> = HashMap::new();
    for addon in own
        .iter()
        .filter(|unit| addon_kind(&unit.unit_type).is_some())
    {
        let gone = addon.died_at.unwrap_or(game_end).min(game_end);
        let Some(builder) = first_host(addon, own) else {
            continue;
        };
        let built_at = addon.completed_at.unwrap_or(gone);
        by_building
            .entry(builder.tag)
            .or_default()
            .building
            .push(Period::new(addon.created_at, built_at));
        if !addon.unit_type.ends_with(REACTOR) || addon.completed_at.is_none() {
            continue;
        }
        for (host, period) in reactor_hosts(addon, builder.tag, built_at, gone, own) {
            by_building.entry(host).or_default().reactor.push(period);
        }
    }
    by_building
}

/// "Barracks" for "BarracksReactor" or "BarracksTechLab"; `None` for other types.
fn addon_kind(unit_type: &str) -> Option<&str> {
    let kind = unit_type
        .strip_suffix(REACTOR)
        .or_else(|| unit_type.strip_suffix(TECH_LAB))?;
    (!kind.is_empty()).then_some(kind)
}

/// The building that started the add-on: of its kind, just left of it.
fn first_host<'a>(addon: &UnitLife, own: &[&'a UnitLife]) -> Option<&'a UnitLife> {
    let kind = addon_kind(&addon.unit_type)?;
    let (x, y) = (i32::from(addon.position.x), i32::from(addon.position.y));
    own.iter().copied().find(|building| {
        building.unit_type == kind
            && building.created_at <= addon.created_at
            && (i32::from(building.position.x) + ADDON_OFFSET_X - x).abs()
                <= ADDON_POSITION_TOLERANCE
            && (i32::from(building.position.y) - y).abs() <= ADDON_POSITION_TOLERANCE
    })
}

/// Which building a finished Reactor was attached to, and when. A building lifting off leaves
/// it as a plain "Reactor"; one landing on it turns it into "<kind>Reactor" on the same loop.
fn reactor_hosts(
    reactor: &UnitLife,
    builder: UnitTag,
    from: GameLoop,
    gone: GameLoop,
    own: &[&UnitLife],
) -> Vec<(UnitTag, Period)> {
    let mut hosts = Vec::new();
    let mut current = Some((builder, from));
    for (at, unit_type) in reactor.type_changes.iter().filter(|(at, _)| *at < gone) {
        if let Some((host, since)) = current.take() {
            hosts.push((host, Period::new(since, *at)));
        }
        current = addon_kind(unit_type)
            .and_then(|kind| landed_at(kind, *at, own))
            .map(|host| (host, *at));
    }
    if let Some((host, since)) = current {
        hosts.push((host, Period::new(since, gone)));
    }
    hosts
}

/// The building of `kind` that landed at `at`.
fn landed_at(kind: &str, at: GameLoop, own: &[&UnitLife]) -> Option<UnitTag> {
    own.iter()
        .filter(|building| building.unit_type == kind)
        .filter_map(|building| {
            let landing = building
                .type_changes
                .iter()
                .filter(|(_, unit_type)| unit_type == kind)
                .map(|(landed, _)| landed.0.abs_diff(at.0))
                .min()?;
            (landing <= LANDING_TOLERANCE_LOOPS).then_some((landing, building.tag))
        })
        .min()
        .map(|(_, tag)| tag)
}

/// One queue per Warp Gate; each warp-in goes to the gate that has been ready longest.
fn warp_gate_slots(own: &[&UnitLife], game_end: GameLoop) -> (Vec<Slot>, u32) {
    let mut gates: Vec<(Slot, GameLoop)> = own
        .iter()
        .map(|unit| warp_gate_time(unit, game_end))
        .filter(|time| !time.is_empty())
        .map(|available| {
            (
                Slot {
                    available,
                    busy: Vec::new(),
                },
                GameLoop(0),
            )
        })
        .collect();
    let mut warp_ins: Vec<(GameLoop, f64)> = own
        .iter()
        .filter(|unit| unit.creator.is_none())
        .filter_map(|unit| Some((unit.created_at, warp_in_cooldown(&unit.unit_type)?)))
        .collect();
    warp_ins.sort_by_key(|warp_in| warp_in.0);

    let mut unplaced = 0;
    for (at, cooldown) in warp_ins {
        let gate = gates
            .iter_mut()
            .filter(|(slot, _)| {
                slot.available
                    .iter()
                    .any(|span| span.start <= at && at < span.end)
            })
            .min_by_key(|(_, ready_at)| *ready_at);
        let Some((slot, ready_at)) = gate else {
            unplaced += 1;
            continue;
        };
        if ready_at.0 > at.0 + COOLDOWN_SLACK_LOOPS {
            unplaced += 1;
        }
        let end = GameLoop(at.0 + GameLoop::from_seconds(cooldown).0);
        slot.busy.push(Period::new(at, end));
        *ready_at = end;
    }
    (gates.into_iter().map(|(slot, _)| slot).collect(), unplaced)
}

fn warp_in_cooldown(unit_type: &str) -> Option<f64> {
    WARP_IN_COOLDOWNS
        .iter()
        .find(|(name, _)| *name == unit_type)
        .map(|(_, seconds)| *seconds)
}

/// When `unit` was a Warp Gate.
fn warp_gate_time(unit: &UnitLife, game_end: GameLoop) -> Vec<Period> {
    let gone = unit.died_at.unwrap_or(game_end).min(game_end);
    let mut changes: Vec<GameLoop> = unit
        .type_changes
        .iter()
        .map(|(at, _)| *at)
        .chain([gone])
        .collect();
    changes.dedup();
    changes
        .windows(2)
        .filter(|pair| pair[0] < gone && type_at(unit, pair[0]) == WARP_GATE)
        .map(|pair| Period::new(pair[0], pair[1].min(gone)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::MapPoint;

    fn at(seconds: f64) -> GameLoop {
        GameLoop::from_seconds(seconds)
    }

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

    fn building(tag: u32, unit_type: &str, x: u8, y: u8) -> UnitLife {
        UnitLife {
            position: MapPoint { x, y },
            ..unit(tag, unit_type, 0.0, None)
        }
    }

    fn snapshot(seconds: f64, minerals: i32) -> StatsSnapshot {
        StatsSnapshot {
            at: at(seconds),
            player_id: 1,
            minerals,
            vespene: 0,
            minerals_per_minute: 0,
            vespene_per_minute: 0,
            workers_active: 0,
            supply_used: 50,
            supply_cap: 100,
            army_value: 0,
            resources_lost: 0,
            resources_killed: 0,
            army_lost: 0,
            army_killed: 0,
        }
    }

    fn run_with(units: &[UnitLife], snapshots: &[StatsSnapshot], end: f64) -> ProductionUsage {
        let snapshot_refs: Vec<&StatsSnapshot> = snapshots.iter().collect();
        production_usage(&ProductionInputs {
            player_id: 1,
            units,
            chrono_casts: &[],
            warp_gate_done: None,
            snapshots: &snapshot_refs,
            supply_blocks: &[],
            game_end: at(end),
        })
    }

    /// Always able to spend.
    fn run(units: &[UnitLife], end: f64) -> ProductionUsage {
        run_with(units, &[snapshot(0.0, 1000)], end)
    }

    fn total(periods: &[Period]) -> f64 {
        periods.iter().map(|period| period.seconds()).sum()
    }

    fn assert_near(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 0.2, "{actual} ≠ {expected}");
    }

    #[test]
    fn constant_training_is_never_idle() {
        // Marines take 18 s.
        let mut units = vec![building(1, "Barracks", 50, 50)];
        units.extend((1..=5).map(|i| unit(10 + i, "Marine", 18.0 * f64::from(i), Some(1))));
        let usage = run(&units, 90.0);
        assert!(usage.idle.is_empty(), "{:?}", usage.idle);
        assert_near(total(&usage.possible), 90.0);
    }

    #[test]
    fn a_pause_between_units_is_idle() {
        let units = vec![
            building(1, "Barracks", 50, 50),
            unit(11, "Marine", 18.0, Some(1)),
            unit(12, "Marine", 18.0 + 10.0 + 18.0, Some(1)),
        ];
        let usage = run(&units, 46.0);
        assert_near(total(&usage.idle), 10.0);
    }

    #[test]
    fn idle_without_money_is_not_counted() {
        let units = vec![building(1, "Barracks", 50, 50)];
        let usage = run_with(&units, &[snapshot(0.0, 50), snapshot(60.0, 400)], 100.0);
        assert_near(total(&usage.possible), 40.0);
        assert_near(total(&usage.idle), 40.0);
    }

    #[test]
    fn a_reactor_adds_a_second_queue() {
        let mut reactor = building(2, "BarracksReactor", 53, 50);
        reactor.created_at = at(0.0);
        reactor.completed_at = Some(at(36.0));
        let mut units = vec![building(1, "Barracks", 50, 50), reactor];
        // One Marine at a time after the Reactor: the second queue stays idle.
        units.extend((1..=3).map(|i| unit(10 + i, "Marine", 36.0 + 18.0 * f64::from(i), Some(1))));
        let usage = run(&units, 90.0);
        // Building the Reactor isn't idle; the second queue is idle from 36 s on.
        assert_near(total(&usage.possible), 54.0 + 54.0);
        assert_near(total(&usage.idle), 54.0);
    }

    #[test]
    fn a_reactor_follows_the_building_that_lands_on_it() {
        let mut barracks = building(1, "Barracks", 50, 50);
        barracks.type_changes = vec![(at(100.0), "BarracksFlying".into())];
        let mut factory = building(3, "Factory", 60, 60);
        factory.type_changes = vec![
            (at(90.0), "FactoryFlying".into()),
            (at(110.0), "Factory".into()),
        ];
        let mut reactor = building(2, "BarracksReactor", 53, 50);
        reactor.completed_at = Some(at(36.0));
        reactor.type_changes = vec![
            (at(100.0), "Reactor".into()),
            (at(110.0), "FactoryReactor".into()),
        ];
        let hosts = reactor_hosts(
            &reactor,
            UnitTag(1),
            at(36.0),
            at(200.0),
            &[&barracks, &factory],
        );
        assert_eq!(
            hosts,
            vec![
                (UnitTag(1), Period::new(at(36.0), at(100.0))),
                (UnitTag(3), Period::new(at(110.0), at(200.0))),
            ]
        );
    }

    #[test]
    fn a_gateway_stops_training_as_it_becomes_a_warp_gate() {
        let mut gateway = building(1, "Gateway", 50, 50);
        gateway.type_changes = vec![(at(60.0), "WarpGate".into())];
        let time = training_time(&gateway, at(100.0));
        assert_eq!(time.len(), 1);
        assert_near(time[0].end.as_seconds(), 53.0);
        assert_eq!(
            warp_gate_time(&gateway, at(100.0)),
            vec![Period::new(at(60.0), at(100.0))]
        );
    }

    #[test]
    fn warp_ins_each_cycle_keep_gates_busy() {
        let mut units: Vec<UnitLife> = (1..=2)
            .map(|tag| {
                let mut gate = building(tag, "Gateway", 50, 50);
                gate.type_changes = vec![(GameLoop(0), "WarpGate".into())];
                gate
            })
            .collect();
        // Stalkers cool a gate down 23 s: two per round keep both gates busy.
        for round in 0..4 {
            for index in 0..2 {
                units.push(unit(
                    10 + round * 2 + index,
                    "Stalker",
                    23.0 * f64::from(round),
                    None,
                ));
            }
        }
        let usage = run(&units, 92.0);
        assert!(usage.idle.is_empty(), "{:?}", usage.idle);
        assert_eq!(usage.unplaced_warp_ins, 0);
    }

    #[test]
    fn one_warp_in_a_round_leaves_the_other_gate_idle() {
        let mut units: Vec<UnitLife> = (1..=2)
            .map(|tag| {
                let mut gate = building(tag, "Gateway", 50, 50);
                gate.type_changes = vec![(GameLoop(0), "WarpGate".into())];
                gate
            })
            .collect();
        units
            .extend((0..4).map(|round| unit(10 + round, "Stalker", 23.0 * f64::from(round), None)));
        let usage = run(&units, 92.0);
        assert_near(total(&usage.idle), 92.0);
        assert_near(total(&usage.possible), 184.0);
    }

    #[test]
    fn a_warp_in_with_no_gate_ready_is_flagged() {
        let mut gate = building(1, "Gateway", 50, 50);
        gate.type_changes = vec![(GameLoop(0), "WarpGate".into())];
        let units = vec![
            gate,
            unit(10, "Zealot", 1.0, None),
            unit(11, "Zealot", 5.0, None),
        ];
        assert_eq!(run(&units, 30.0).unplaced_warp_ins, 1);
    }

    #[test]
    fn mostly_idle_needs_half_the_queues() {
        let usage = ProductionUsage {
            // Four queues from 0 to 60 s; one idle 0–60 s, a second 20–40 s.
            possible: vec![Period::new(at(0.0), at(60.0)); 4],
            idle: vec![
                Period::new(at(0.0), at(60.0)),
                Period::new(at(20.0), at(40.0)),
            ],
            unplaced_warp_ins: 0,
        };
        assert_eq!(usage.mostly_idle(), vec![Period::new(at(20.0), at(40.0))]);
    }
}
