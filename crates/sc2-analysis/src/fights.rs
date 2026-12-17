//! Fights: stretches where the armies traded a fight's worth of units, and the first of them.
//!
//! Over 150 pro 1v1s, [`fights`] found about four per game, a median of 22 s long (90 % under
//! 75 s). [`first_fight`] keeps its own 30 s window rule: it is stored per game.
//!
//! Army losses only, so a scouting worker or a raided building doesn't count. In 1v1s
//! (yours, and pro games from 2025 tournaments) the first such window fell at a median of
//! about 6:00 for you and 5:45 for pros, with early harass (an Adept, a few Zerglings) staying
//! under the threshold.
//!
//! Resources come from the game's own running totals (a stats snapshot every ~7 s), so they
//! stay right across balance patches without a cost table; unit deaths only name what died
//! and pin a fight's start and end to the second.

use crate::build_times::{ALIASES, STRUCTURES};
use sc2_model::{GameLoop, Replay, StatsSnapshot, UnitLife, UnitTag};
use std::collections::{BTreeMap, HashMap};

/// Army resources lost by all players together within [`FIGHT_WINDOW_SECONDS`]: about four
/// Stalkers or eight Roaches' worth.
const FIGHT_MIN_RESOURCES: i32 = 400;
const FIGHT_WINDOW_SECONDS: f64 = 30.0;
/// Army resources lost between two snapshots (~7 s) that keep a fight going.
const ACTIVE_MIN_RESOURCES: i32 = 150;
/// One quiet snapshot interval is a regroup within a fight; two end it. Longer lulls merged
/// pro games' constant skirmishing into fights minutes long.
const FIGHT_LULL_SECONDS: f64 = 8.0;

const WORKERS: &[&str] = &["Probe", "SCV", "Drone"];
/// Structures that only exist as a morph of one in [`STRUCTURES`], or as a bare add-on.
const MORPHED_STRUCTURES: &[&str] = &[
    "WarpGate",
    "OrbitalCommand",
    "PlanetaryFortress",
    "Lair",
    "Hive",
    "GreaterSpire",
    "NydusCanal",
    "Reactor",
    "TechLab",
];
/// Units that cost nothing or are spawned by another unit; listing them would bury the real losses.
const FREE_UNITS: &[&str] = &[
    "Larva",
    "Egg",
    "Broodling",
    "BroodlingEscort",
    "LocustMP",
    "Interceptor",
    "MULE",
    "AutoTurret",
    "OracleStasisTrap",
    "CreepTumor",
    "CreepTumorQueen",
];
const CHANGELING_PREFIX: &str = "Changeling";
/// Modes a unit switches between, named as the unit itself.
const MODE_NAMES: &[(&str, &str)] = &[
    ("SwarmHostBurrowedMP", "SwarmHostMP"),
    ("LiberatorAG", "Liberator"),
    ("ThorAP", "Thor"),
    ("VikingAssault", "VikingFighter"),
    ("GhostAlternate", "Ghost"),
];
const MODE_SUFFIXES: &[&str] = &[
    "Burrowed",
    "Sieged",
    "Lowered",
    "Flying",
    "Uprooted",
    "Phasing",
    "SiegeMode",
];

/// A stretch of the game in which the armies kept trading.
#[derive(Debug, Clone, PartialEq)]
pub struct Fight {
    /// The first and last army unit to die in it, or the stats snapshots around its losses
    /// when no listed unit died.
    pub start: GameLoop,
    pub end: GameLoop,
    /// One per player, in player id order.
    pub sides: Vec<FightSide>,
}

/// One player's part in a fight. Resources come from the stats snapshots around it, so
/// they are up to ~7 s wider than the fight itself.
#[derive(Debug, Clone, PartialEq)]
pub struct FightSide {
    pub player_id: u8,
    /// Army value just before and just after, in resources.
    pub army_before: i32,
    pub army_after: i32,
    pub army_lost: i32,
    /// Army units that died, most first.
    pub units_lost: Vec<UnitsLost>,
    pub workers_lost: u32,
    pub structures_lost: u32,
    /// Every counted loss (army, workers, structures) by what killed it, most first.
    pub losses_to: Vec<LossesTo>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LossesTo {
    /// Replay name, modes folded in.
    pub unit: String,
    /// The killer's replay name, modes folded in ("LurkerMPBurrowed" is "LurkerMP"); `None`
    /// when the replay doesn't say.
    pub killer: Option<String>,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnitsLost {
    /// Replay name, modes folded in ("SiegeTankSieged" counts as "SiegeTank").
    pub unit: String,
    pub count: u32,
}

/// Every player's stats snapshots, for running totals at any time.
struct Totals<'a> {
    by_player: BTreeMap<u8, Vec<&'a StatsSnapshot>>,
    /// Every snapshot time, in order.
    times: Vec<u32>,
}

impl<'a> Totals<'a> {
    fn new(stats: &'a [StatsSnapshot]) -> Self {
        let mut by_player: BTreeMap<u8, Vec<&StatsSnapshot>> = BTreeMap::new();
        for snapshot in stats {
            by_player
                .entry(snapshot.player_id)
                .or_default()
                .push(snapshot);
        }
        let mut times: Vec<u32> = stats.iter().map(|snapshot| snapshot.at.0).collect();
        times.sort_unstable();
        times.dedup();
        Self { by_player, times }
    }

    /// Army resources all players together had lost by `at`.
    fn lost_at(&self, at: u32) -> i32 {
        self.by_player
            .values()
            .map(|snapshots| lost_by(snapshots, at))
            .sum()
    }

    /// Snapshot times at which the armies had lost a fight's worth within the window before.
    fn fight_times(&self) -> impl Iterator<Item = u32> + '_ {
        let window = GameLoop::from_seconds(FIGHT_WINDOW_SECONDS).0;
        // Army losses are running totals, so a window's losses are the difference across it.
        self.times.iter().copied().filter(move |&at| {
            self.lost_at(at) - self.lost_at(at.saturating_sub(window)) >= FIGHT_MIN_RESOURCES
        })
    }
}

/// The player's latest snapshot at or before `at`.
fn snapshot_at<'s>(snapshots: &[&'s StatsSnapshot], at: u32) -> Option<&'s StatsSnapshot> {
    snapshots
        .iter()
        .take_while(|snapshot| snapshot.at.0 <= at)
        .last()
        .copied()
}

fn lost_by(snapshots: &[&StatsSnapshot], at: u32) -> i32 {
    snapshot_at(snapshots, at).map_or(0, |snapshot| snapshot.army_lost)
}

/// The end of the first window in which the armies lost [`FIGHT_MIN_RESOURCES`] between them;
/// `None` if they never did.
pub fn first_fight(stats: &[StatsSnapshot]) -> Option<GameLoop> {
    Totals::new(stats).fight_times().next().map(GameLoop)
}

/// Every fight in the game, in order.
pub fn fights(replay: &Replay) -> Vec<Fight> {
    let totals = Totals::new(&replay.stats);
    let deaths = combat_deaths(&replay.units);
    fight_spans(&totals)
        .into_iter()
        .map(|(from, to)| fight(&totals, &deaths, from, to))
        .collect()
}

/// Runs of snapshot intervals in which the armies lost [`ACTIVE_MIN_RESOURCES`] or more,
/// quiet stretches up to [`FIGHT_LULL_SECONDS`] bridged, as (from, to) snapshot loops; only
/// runs that lost [`FIGHT_MIN_RESOURCES`] in all.
fn fight_spans(totals: &Totals) -> Vec<(u32, u32)> {
    let lull = GameLoop::from_seconds(FIGHT_LULL_SECONDS).0;
    let mut spans: Vec<(u32, u32)> = Vec::new();
    for pair in totals.times.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if totals.lost_at(to) - totals.lost_at(from) < ACTIVE_MIN_RESOURCES {
            continue;
        }
        match spans.last_mut() {
            Some(last) if from <= last.1 + lull => last.1 = to,
            _ => spans.push((from, to)),
        }
    }
    spans.retain(|&(from, to)| totals.lost_at(to) - totals.lost_at(from) >= FIGHT_MIN_RESOURCES);
    spans
}

fn fight(totals: &Totals, deaths: &[Death], from: u32, to: u32) -> Fight {
    let inside: Vec<&Death> = deaths
        .iter()
        .filter(|death| from < death.at.0 && death.at.0 <= to)
        .collect();
    let army_deaths = || {
        inside
            .iter()
            .filter(|death| matches!(death.kind, Loss::Army(_)))
            .map(|death| death.at)
    };
    Fight {
        start: army_deaths().min().unwrap_or(GameLoop(from)),
        end: army_deaths().max().unwrap_or(GameLoop(to)),
        sides: totals
            .by_player
            .iter()
            .map(|(&player_id, snapshots)| side(player_id, snapshots, &inside, from, to))
            .collect(),
    }
}

fn side(
    player_id: u8,
    snapshots: &[&StatsSnapshot],
    deaths: &[&Death],
    from: u32,
    to: u32,
) -> FightSide {
    let army_at = |at| snapshot_at(snapshots, at).map_or(0, |snapshot| snapshot.army_value);
    let mut units: BTreeMap<&str, u32> = BTreeMap::new();
    let (mut workers_lost, mut structures_lost) = (0, 0);
    for death in deaths.iter().filter(|death| death.owner == player_id) {
        match &death.kind {
            Loss::Army(unit) => *units.entry(unit).or_default() += 1,
            Loss::Worker => workers_lost += 1,
            Loss::Structure => structures_lost += 1,
        }
    }
    let mut by_killer: BTreeMap<(&str, Option<&str>), u32> = BTreeMap::new();
    for death in deaths.iter().filter(|death| death.owner == player_id) {
        *by_killer
            .entry((&death.unit, death.killer.as_deref()))
            .or_default() += 1;
    }
    let mut losses_to: Vec<LossesTo> = by_killer
        .into_iter()
        .map(|((unit, killer), count)| LossesTo {
            unit: unit.to_owned(),
            killer: killer.map(str::to_owned),
            count,
        })
        .collect();
    losses_to.sort_by_key(|loss| std::cmp::Reverse(loss.count));
    let mut units_lost: Vec<UnitsLost> = units
        .into_iter()
        .map(|(unit, count)| UnitsLost {
            unit: unit.to_owned(),
            count,
        })
        .collect();
    units_lost.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.unit.cmp(&b.unit)));
    FightSide {
        player_id,
        army_before: army_at(from),
        army_after: army_at(to),
        army_lost: lost_by(snapshots, to) - lost_by(snapshots, from),
        units_lost,
        workers_lost,
        structures_lost,
        losses_to,
    }
}

struct Death {
    at: GameLoop,
    owner: u8,
    kind: Loss,
    /// Modes folded in, as for [`Loss::Army`].
    unit: String,
    /// The killing unit's type at the time, modes folded in; `None` when the replay doesn't say.
    killer: Option<String>,
}

enum Loss {
    /// The unit's name, modes folded in.
    Army(String),
    Worker,
    Structure,
}

/// Units killed by another player (not cancelled, morphed or expired), free units left out.
fn combat_deaths(units: &[UnitLife]) -> Vec<Death> {
    let by_tag: HashMap<UnitTag, &UnitLife> = units.iter().map(|unit| (unit.tag, unit)).collect();
    units
        .iter()
        .filter_map(|unit| {
            let at = unit.died_at?;
            let killing_player = unit.killed_by?;
            if killing_player == unit.owner || unit.owner == 0 {
                return None;
            }
            let name = base_name(type_at(unit, at));
            let kind = loss_kind(&name)?;
            let killer = unit
                .killer
                .and_then(|tag| by_tag.get(&tag))
                .map(|killer| base_name(type_at(killer, at)));
            Some(Death {
                at,
                owner: unit.owner,
                kind,
                unit: name,
                killer,
            })
        })
        .collect()
}

fn type_at(unit: &UnitLife, at: GameLoop) -> &str {
    unit.type_changes
        .iter()
        .take_while(|(changed_at, _)| *changed_at <= at)
        .last()
        .map_or(&unit.unit_type, |(_, name)| name)
}

/// The unit a mode belongs to: "SiegeTankSieged" → "SiegeTank".
fn base_name(name: &str) -> String {
    if let Some((_, base)) = MODE_NAMES.iter().find(|(mode, _)| *mode == name) {
        return (*base).to_owned();
    }
    MODE_SUFFIXES
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .unwrap_or(name)
        .to_owned()
}

/// `None` for free units.
fn loss_kind(name: &str) -> Option<Loss> {
    let is_structure = STRUCTURES.contains(&name)
        || MORPHED_STRUCTURES.contains(&name)
        || ALIASES.iter().any(|(alias, _)| *alias == name);
    if FREE_UNITS.contains(&name) || name.starts_with(CHANGELING_PREFIX) {
        None
    } else if WORKERS.contains(&name) {
        Some(Loss::Worker)
    } else if is_structure {
        Some(Loss::Structure)
    } else {
        Some(Loss::Army(name.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::{MapPoint, UnitTag};

    fn snapshot(seconds: f64, player_id: u8, army_lost: i32) -> StatsSnapshot {
        valued(seconds, player_id, army_lost, 0)
    }

    fn valued(seconds: f64, player_id: u8, army_lost: i32, army_value: i32) -> StatsSnapshot {
        StatsSnapshot {
            at: GameLoop::from_seconds(seconds),
            player_id,
            minerals: 0,
            vespene: 0,
            minerals_per_minute: 0,
            vespene_per_minute: 0,
            workers_active: 0,
            supply_used: 0,
            supply_cap: 0,
            army_value,
            resources_lost: 0,
            resources_killed: 0,
            army_lost,
            army_killed: 0,
        }
    }

    #[test]
    fn both_sides_losses_within_the_window_make_a_fight() {
        let stats = [
            // Harass trickles in over minutes: 300 in all, never 400 within 30 s.
            snapshot(120.0, 1, 100),
            snapshot(120.0, 2, 0),
            snapshot(200.0, 1, 200),
            snapshot(280.0, 1, 300),
            // Then a fight: 250 + 250 within 30 s.
            snapshot(330.0, 1, 450),
            snapshot(330.0, 2, 150),
            snapshot(350.0, 1, 550),
            snapshot(350.0, 2, 250),
        ];
        assert_eq!(first_fight(&stats), Some(GameLoop::from_seconds(350.0)));
    }

    #[test]
    fn no_fight_without_enough_losses() {
        let stats = [snapshot(100.0, 1, 50), snapshot(500.0, 2, 300)];
        assert_eq!(first_fight(&stats), None);
    }

    fn death(owner: u8, unit_type: &str, died: f64, killed_by: u8) -> UnitLife {
        killed(owner, unit_type, died, killed_by, None)
    }

    fn killed(
        owner: u8,
        unit_type: &str,
        died: f64,
        killed_by: u8,
        killer: Option<UnitTag>,
    ) -> UnitLife {
        UnitLife {
            tag: UnitTag(0),
            owner,
            unit_type: unit_type.into(),
            position: MapPoint { x: 0, y: 0 },
            created_at: GameLoop(0),
            completed_at: Some(GameLoop(0)),
            died_at: Some(GameLoop::from_seconds(died)),
            killed_by: Some(killed_by),
            killer,
            creator: None,
            type_changes: vec![],
        }
    }

    fn replay(stats: Vec<StatsSnapshot>, units: Vec<UnitLife>) -> Replay {
        Replay {
            map: "Test".into(),
            ended_at_unix: 0,
            game_build: 0,
            duration: GameLoop::from_seconds(600.0),
            players: vec![],
            builds: vec![],
            stats,
            units,
            commands: vec![],
            actions: vec![],
        }
    }

    /// Both players' snapshots at the given times, with each one's running army losses.
    fn both(times: &[f64], lost: [&[i32]; 2], value: [&[i32]; 2]) -> Vec<StatsSnapshot> {
        let mut stats = Vec::new();
        for (index, &seconds) in times.iter().enumerate() {
            for player in 0..2 {
                stats.push(valued(
                    seconds,
                    player as u8 + 1,
                    lost[player][index],
                    value[player][index],
                ));
            }
        }
        stats
    }

    #[test]
    fn a_fight_runs_from_the_first_to_the_last_army_death() {
        let times = [300.0, 307.0, 314.0, 321.0, 328.0, 335.0];
        let stats = both(
            &times,
            [&[0, 0, 200, 350, 350, 350], &[0, 0, 100, 300, 300, 300]],
            [&[1000; 6], &[900, 900, 800, 600, 600, 600]],
        );
        let mut burrowed_roach = death(2, "Roach", 318.0, 1);
        burrowed_roach.type_changes = vec![(GameLoop::from_seconds(315.0), "RoachBurrowed".into())];
        let units = vec![
            death(1, "Stalker", 310.0, 2),
            death(2, "Roach", 312.0, 1),
            burrowed_roach,
            death(2, "Drone", 316.0, 1),
            // Free, cancelled and outside the fight: not counted.
            death(2, "Broodling", 317.0, 1),
            death(1, "Pylon", 313.0, 1),
            death(1, "Zealot", 400.0, 2),
        ];
        let found = fights(&replay(stats, units));
        assert_eq!(found.len(), 1);
        let fight = &found[0];
        assert_eq!(fight.start, GameLoop::from_seconds(310.0));
        assert_eq!(fight.end, GameLoop::from_seconds(318.0));
        let (own, enemy) = (&fight.sides[0], &fight.sides[1]);
        assert_eq!((own.army_lost, enemy.army_lost), (350, 300));
        assert_eq!((enemy.army_before, enemy.army_after), (900, 600));
        let units = |side: &FightSide| -> Vec<(String, u32)> {
            side.units_lost
                .iter()
                .map(|lost| (lost.unit.clone(), lost.count))
                .collect()
        };
        assert_eq!(units(own), vec![("Stalker".into(), 1)]);
        assert_eq!(units(enemy), vec![("Roach".into(), 2)]);
        assert_eq!((enemy.workers_lost, own.structures_lost), (1, 0));
    }

    #[test]
    fn losses_name_their_killer_as_it_was_at_the_kill() {
        let times = [300.0, 307.0, 314.0];
        let stats = both(&times, [&[0, 500, 500], &[0, 0, 0]], [&[0; 3], &[0; 3]]);
        let mut lurker = death(2, "LurkerMP", 900.0, 1);
        lurker.tag = UnitTag(7);
        lurker.type_changes = vec![(GameLoop::from_seconds(200.0), "LurkerMPBurrowed".into())];
        let units = vec![
            lurker,
            killed(1, "Zealot", 302.0, 2, Some(UnitTag(7))),
            killed(1, "Zealot", 304.0, 2, Some(UnitTag(7))),
            killed(1, "Observer", 305.0, 2, None),
        ];
        let found = fights(&replay(stats, units));
        let losses: Vec<(&str, Option<&str>, u32)> = found[0].sides[0]
            .losses_to
            .iter()
            .map(|loss| (loss.unit.as_str(), loss.killer.as_deref(), loss.count))
            .collect();
        assert_eq!(
            losses,
            vec![("Zealot", Some("LurkerMP"), 2), ("Observer", None, 1)]
        );
    }

    #[test]
    fn fights_minutes_apart_stay_apart() {
        let times = [300.0, 307.0, 314.0, 500.0, 507.0, 514.0];
        let stats = both(
            &times,
            [&[0, 300, 300, 300, 600, 600], &[0, 200, 200, 200, 400, 400]],
            [&[0; 6], &[0; 6]],
        );
        let found = fights(&replay(stats, vec![]));
        let spans: Vec<(GameLoop, GameLoop)> =
            found.iter().map(|fight| (fight.start, fight.end)).collect();
        // No unit deaths, so the snapshots around the losses bound them.
        let at = GameLoop::from_seconds;
        assert_eq!(spans, vec![(at(300.0), at(307.0)), (at(500.0), at(507.0))]);
    }

    #[test]
    fn one_quiet_interval_is_a_regroup_two_end_the_fight() {
        let times = [300.0, 307.0, 314.0, 321.0, 328.0, 335.0, 342.0];
        let stats = both(
            &times,
            // Losses in intervals 1, 3 (one quiet between) and 6 (two quiet before).
            [&[0, 200, 200, 400, 400, 400, 600], &[0, 0, 0, 0, 0, 0, 200]],
            [&[0; 7], &[0; 7]],
        );
        let spans: Vec<(GameLoop, GameLoop)> = fights(&replay(stats, vec![]))
            .iter()
            .map(|fight| (fight.start, fight.end))
            .collect();
        let at = GameLoop::from_seconds;
        assert_eq!(spans, vec![(at(300.0), at(321.0)), (at(335.0), at(342.0))]);
    }

    #[test]
    fn modes_count_as_their_unit() {
        assert_eq!(base_name("SiegeTankSieged"), "SiegeTank");
        assert_eq!(base_name("LiberatorAG"), "Liberator");
        assert_eq!(base_name("LurkerMPBurrowed"), "LurkerMP");
        assert!(matches!(
            loss_kind(&base_name("OrbitalCommandFlying")),
            Some(Loss::Structure)
        ));
        assert!(loss_kind(&base_name("ChangelingMarineShield")).is_none());
        assert!(loss_kind(&base_name("LocustMPFlying")).is_none());
    }
}
