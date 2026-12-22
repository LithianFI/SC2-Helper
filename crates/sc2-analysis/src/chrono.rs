//! Chrono Boost usage, from cast commands and a model of each Nexus's energy.
//!
//! Commands do not say which Nexus cast the spell, so each cast is charged to the Nexus
//! with the most energy, which is what the game does when several Nexuses are selected.

use crate::period::{self, Period};
use sc2_model::{Command, GameLoop, UnitLife, UnitTag};
use std::collections::HashMap;

// Balance values (LotV, patch 5.0.x).
const CHRONO_ENERGY_COST: f64 = 50.0;
/// A Nexus starts with this much energy when it finishes (the starting Nexus too).
const NEXUS_START_ENERGY: f64 = 50.0;
const NEXUS_MAX_ENERGY: f64 = 200.0;
const NEXUS_ENERGY_PER_SECOND: f64 = 0.7875;
pub const CHRONO_DURATION_SECONDS: f64 = 20.0;
/// How much faster a boosted building works.
pub const CHRONO_SPEED_MULTIPLIER: f64 = 1.5;
/// Gateways train twice as fast once Warp Gate research is done (27 s Zealots and Stalkers
/// come out 13.5 s apart; measured on 179 replays).
const GATEWAY_SPEED_AFTER_WARP_GATE: f64 = 2.0;

pub const NEXUS: &str = "Nexus";

#[derive(Debug, Clone, PartialEq)]
pub struct ChronoUsage {
    pub casts: u32,
    /// Casts the energy model could not pay for; non-zero means the model is off.
    pub unexplained_casts: u32,
    /// Casts, energy available and energy wasted at full, by game minute.
    pub by_minute: Vec<ChronoMinute>,
}

/// One game minute of Chrono usage, in casts.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ChronoMinute {
    pub casts: u32,
    /// Energy that came in this minute (a new Nexus's starting energy included).
    pub available: f64,
    pub wasted: f64,
}

/// One cast: when, and its target's type at that moment (`WarpGate`, `Nexus`); `None` if
/// the target is not in the replay's units.
#[derive(Debug, Clone, PartialEq)]
pub struct ChronoCast {
    pub at: GameLoop,
    pub target: Option<String>,
}

struct NexusEnergy {
    available_from: GameLoop,
    gone_at: Option<GameLoop>,
    energy: f64,
    updated_at: GameLoop,
}

impl NexusEnergy {
    fn is_active(&self, at: GameLoop) -> bool {
        self.available_from <= at && self.gone_at.is_none_or(|gone| at < gone)
    }

    /// Regenerates up to `at`, returning the energy lost to the cap.
    fn advance(&mut self, at: GameLoop) -> f64 {
        let until = self.gone_at.map_or(at, |gone| gone.min(at));
        if until <= self.updated_at || until <= self.available_from {
            return 0.0;
        }
        let from = self.updated_at.max(self.available_from);
        let gained = (until.as_seconds() - from.as_seconds()) * NEXUS_ENERGY_PER_SECOND;
        let overflow = (self.energy + gained - NEXUS_MAX_ENERGY).max(0.0);
        self.energy = (self.energy + gained).min(NEXUS_MAX_ENERGY);
        self.updated_at = until;
        overflow
    }
}

pub fn chrono_usage(nexuses: &[&UnitLife], casts: &[&Command], game_end: GameLoop) -> ChronoUsage {
    let mut pool: Vec<NexusEnergy> = nexuses
        .iter()
        .filter_map(|nexus| new_energy(nexus))
        .collect();
    let minutes = period::minute_count(game_end);
    let mut by_minute = vec![ChronoMinute::default(); minutes];
    let mut unexplained_casts = 0;
    // Advancing at each minute's end too keeps every stretch of regeneration within one minute.
    let mut minute_ends = (1..minutes)
        .map(|minute| GameLoop::from_seconds(minute as f64 * sc2_model::SECONDS_PER_MINUTE))
        .peekable();
    for cast in casts {
        while let Some(end) = minute_ends.next_if(|end| *end <= cast.at) {
            let lost = advance_all(&mut pool, end);
            by_minute[period::minute_of(end, minutes).saturating_sub(1)].wasted += lost;
        }
        let minute = period::minute_of(cast.at, minutes);
        by_minute[minute].wasted += advance_all(&mut pool, cast.at);
        by_minute[minute].casts += 1;
        let caster = pool
            .iter_mut()
            .filter(|nexus| nexus.is_active(cast.at))
            .max_by(|a, b| a.energy.total_cmp(&b.energy));
        match caster {
            Some(nexus) if nexus.energy >= CHRONO_ENERGY_COST => nexus.energy -= CHRONO_ENERGY_COST,
            _ => unexplained_casts += 1,
        }
    }
    for end in minute_ends {
        let lost = advance_all(&mut pool, end);
        by_minute[period::minute_of(end, minutes).saturating_sub(1)].wasted += lost;
    }
    if let Some(last) = by_minute.last_mut() {
        last.wasted += advance_all(&mut pool, game_end);
    }
    add_energy_by_minute(&mut by_minute, nexuses, game_end);
    for minute in &mut by_minute {
        minute.available /= CHRONO_ENERGY_COST;
        minute.wasted /= CHRONO_ENERGY_COST;
    }

    ChronoUsage {
        casts: casts.len() as u32,
        unexplained_casts,
        by_minute,
    }
}

/// Regenerates every Nexus up to `at`; returns the energy lost to the cap.
fn advance_all(pool: &mut [NexusEnergy], at: GameLoop) -> f64 {
    pool.iter_mut().map(|nexus| nexus.advance(at)).sum()
}

/// Adds each finished Nexus's starting energy and regeneration to the minutes they came in.
fn add_energy_by_minute(by_minute: &mut [ChronoMinute], nexuses: &[&UnitLife], game_end: GameLoop) {
    let minutes = by_minute.len();
    let mut alive = Vec::new();
    for nexus in nexuses {
        let Some(from) = nexus.completed_at.filter(|from| *from < game_end) else {
            continue;
        };
        by_minute[period::minute_of(from, minutes)].available += NEXUS_START_ENERGY;
        alive.push(Period::new(
            from,
            nexus.died_at.unwrap_or(game_end).min(game_end),
        ));
    }
    for (minute, seconds) in by_minute
        .iter_mut()
        .zip(period::seconds_by_minute(&alive, minutes))
    {
        minute.available += seconds * NEXUS_ENERGY_PER_SECOND;
    }
}

fn new_energy(nexus: &UnitLife) -> Option<NexusEnergy> {
    let available_from = nexus.completed_at?;
    Some(NexusEnergy {
        available_from,
        gone_at: nexus.died_at,
        energy: NEXUS_START_ENERGY,
        updated_at: available_from,
    })
}

pub fn casts_with_targets(
    casts: &[&Command],
    units_by_tag: &HashMap<UnitTag, &UnitLife>,
) -> Vec<ChronoCast> {
    casts
        .iter()
        .map(|cast| ChronoCast {
            at: cast.at,
            target: cast
                .target_unit
                .and_then(|tag| units_by_tag.get(&tag))
                .map(|unit| type_at(unit, cast.at).to_owned()),
        })
        .collect()
}

pub fn type_at(unit: &UnitLife, at: GameLoop) -> &str {
    unit.type_changes
        .iter()
        .take_while(|(changed_at, _)| *changed_at <= at)
        .last()
        .map_or(unit.unit_type.as_str(), |(_, unit_type)| unit_type.as_str())
}

/// When work of `work_seconds` that finished at `finish` began, given the building's Chrono
/// windows (merged, in time order) and, for a Gateway, when it started training twice as fast
/// (`doubled_from`, Warp Gate research done). Faster stretches count for more work.
pub fn work_start(
    finish: GameLoop,
    work_seconds: f64,
    boosted: &[Period],
    doubled_from: Option<GameLoop>,
) -> GameLoop {
    let mut remaining = f64::from(GameLoop::from_seconds(work_seconds).0);
    let mut cursor = f64::from(finish.0);
    while cursor > 0.0 {
        let segment_start = previous_speed_change(cursor, boosted, doubled_from);
        let speed = speed_before(cursor, boosted, doubled_from);
        let work = (cursor - segment_start) * speed;
        if work >= remaining {
            return loop_at(cursor - remaining / speed);
        }
        remaining -= work;
        cursor = segment_start;
    }
    GameLoop(0)
}

/// The latest moment before `cursor` where the speed changes, or 0.
fn previous_speed_change(cursor: f64, boosted: &[Period], doubled_from: Option<GameLoop>) -> f64 {
    boosted
        .iter()
        .flat_map(|window| [window.start, window.end])
        .chain(doubled_from)
        .map(|at| f64::from(at.0))
        .filter(|&at| at < cursor)
        .fold(0.0, f64::max)
}

/// Work done per loop just before `cursor`.
fn speed_before(cursor: f64, boosted: &[Period], doubled_from: Option<GameLoop>) -> f64 {
    let is_boosted = boosted
        .iter()
        .any(|window| f64::from(window.start.0) < cursor && cursor <= f64::from(window.end.0));
    let is_doubled = doubled_from.is_some_and(|from| f64::from(from.0) < cursor);
    let chrono = if is_boosted {
        CHRONO_SPEED_MULTIPLIER
    } else {
        1.0
    };
    let gateway = if is_doubled {
        GATEWAY_SPEED_AFTER_WARP_GATE
    } else {
        1.0
    };
    chrono * gateway
}

fn loop_at(loops: f64) -> GameLoop {
    GameLoop(loops.max(0.0).round() as u32)
}

/// When each unit was under Chrono Boost, from casts targeting it. Recasting while
/// active does not stack, so overlapping windows are merged by the caller.
pub fn boosted_windows(casts: &[&Command]) -> HashMap<UnitTag, Vec<Period>> {
    let duration = GameLoop::from_seconds(CHRONO_DURATION_SECONDS).0;
    let mut windows: HashMap<UnitTag, Vec<Period>> = HashMap::new();
    for cast in casts {
        if let Some(target) = cast.target_unit {
            windows
                .entry(target)
                .or_default()
                .push(Period::new(cast.at, GameLoop(cast.at.0 + duration)));
        }
    }
    windows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nexus(tag: u32, completed: u32) -> UnitLife {
        UnitLife {
            tag: UnitTag(tag),
            owner: 1,
            unit_type: NEXUS.into(),
            position: Default::default(),
            created_at: GameLoop(0),
            completed_at: Some(GameLoop(completed)),
            died_at: None,
            killed_by: None,
            killer: None,
            creator: None,
            type_changes: vec![],
        }
    }

    fn cast(at_seconds: f64, target: u32) -> Command {
        Command {
            at: GameLoop::from_seconds(at_seconds),
            player_id: 1,
            ability_id: 724,
            ability_command: 0,
            target_unit: Some(UnitTag(target)),
        }
    }

    fn available(usage: &ChronoUsage) -> f64 {
        usage.by_minute.iter().map(|minute| minute.available).sum()
    }

    fn wasted(usage: &ChronoUsage) -> f64 {
        usage.by_minute.iter().map(|minute| minute.wasted).sum()
    }

    #[test]
    fn idle_nexus_wastes_energy_at_cap() {
        let main = nexus(1, 0);
        // 50 start + 0.7875/s reaches 200 after ~190 s; 400 s gives ~165 energy over the cap.
        let usage = chrono_usage(&[&main], &[], GameLoop::from_seconds(400.0));
        assert_eq!(usage.casts, 0);
        assert!((available(&usage) - (50.0 + 400.0 * 0.7875) / 50.0).abs() < 0.01);
        assert!((wasted(&usage) - 3.3).abs() < 0.05, "{usage:?}");
    }

    #[test]
    fn minutes_add_up_to_the_game() {
        let main = nexus(1, 0);
        let casts = [cast(30.0, 1), cast(250.0, 1)];
        let usage = chrono_usage(
            &[&main],
            &casts.iter().collect::<Vec<_>>(),
            GameLoop::from_seconds(400.0),
        );
        assert_eq!(usage.by_minute.len(), 7);
        assert!((available(&usage) - (50.0 + 400.0 * 0.7875) / 50.0).abs() < 0.01);
        // 23.6 energy left at 30 s; 146.9 after the 250 s cast; full again at ~317 s.
        let wasted_minutes: Vec<usize> = (0..7)
            .filter(|&minute| usage.by_minute[minute].wasted > 0.0)
            .collect();
        assert_eq!(wasted_minutes, [5, 6], "{usage:?}");
        assert_eq!(usage.by_minute[0].casts, 1);
        assert_eq!(usage.by_minute[4].casts, 1);
        // The first minute's energy: 50 to start plus 60 s of regeneration.
        assert!((usage.by_minute[0].available - (50.0 + 60.0 * 0.7875) / 50.0).abs() < 0.01);
    }

    #[test]
    fn regular_casting_wastes_nothing() {
        let main = nexus(1, 0);
        // One cast per ~63.5 s of regeneration keeps the Nexus below the cap.
        let casts: Vec<Command> = (0..6).map(|i| cast(f64::from(i) * 70.0, 1)).collect();
        let refs: Vec<&Command> = casts.iter().collect();
        let usage = chrono_usage(&[&main], &refs, GameLoop::from_seconds(420.0));
        assert_eq!((usage.casts, usage.unexplained_casts), (6, 0));
        assert_eq!(wasted(&usage), 0.0);
    }

    #[test]
    fn cast_without_energy_is_flagged() {
        let main = nexus(1, 0);
        let casts = [cast(1.0, 1), cast(2.0, 1)];
        let refs: Vec<&Command> = casts.iter().collect();
        let usage = chrono_usage(&[&main], &refs, GameLoop::from_seconds(10.0));
        assert_eq!(usage.unexplained_casts, 1);
    }
}
