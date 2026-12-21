//! One opening's steps timed over many games: when pros start each step (median and middle
//! half) against when the owner does, and the pro game closest to the rest, as a real build to
//! follow instead of a made-up average.
//!
//! A step is the nth structure of a name (the second Gateway), or the first of a unit or
//! research: the eighth Zergling says nothing about a build. Steps are kept when at least half
//! the pro games made them, so one player's quirk does not become the standard.

use crate::build_diff::ItemKind;
use crate::fights::WORKERS;
use crate::{StartedItem, start_evidence, started_items, supply_count};
use sc2_model::Replay;
use std::collections::HashMap;

/// Items started before this are the opening build that gets stored.
pub const OPENING_BUILD_SECONDS: f64 = 360.0;
/// As the benchmarks: fewer games say too little.
pub const MIN_GAMES: usize = 5;
/// Share of pro games that must have made a step for it to count as part of the opening.
const MIN_STEP_SHARE: f64 = 0.5;
/// When one of two games skipped a step: about the time a skipped Gateway or a late tech
/// path costs, so missing steps weigh like a real delay.
const MISSING_STEP_SECONDS: f64 = 60.0;

/// The player's items started in the opening, workers left out (they are constant production,
/// not build steps), by start time.
pub fn opening_items(replay: &Replay, player_id: u8) -> Vec<StartedItem> {
    let Some(build) = replay.build_of(player_id) else {
        return Vec::new();
    };
    let evidence = start_evidence(replay, player_id);
    let supply = supply_count(&replay.units, player_id, &evidence);
    started_items(build, &evidence, &supply)
        .into_iter()
        .filter(|item| item.start_seconds < OPENING_BUILD_SECONDS && !WORKERS.contains(&item.name))
        .collect()
}

/// The median and middle half of a step's start, over the games that made it.
#[derive(Debug, Clone, PartialEq)]
pub struct StepSpread {
    pub median_seconds: f64,
    pub low_seconds: f64,
    pub high_seconds: f64,
    /// Supply when it started, as the median ("14 Pylon").
    pub median_supply: u32,
    /// Games that made the step, of all the games.
    pub games: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepTiming {
    pub name: &'static str,
    /// 1 for the first of the name.
    pub nth: usize,
    pub kind: ItemKind,
    pub reference: StepSpread,
    /// `None` when fewer than [`MIN_GAMES`] of the owner's games made the step.
    pub own: Option<StepSpread>,
    /// The owner's median start is past the pros' middle half.
    pub is_late: bool,
}

/// The opening's steps by the pros' median start; empty with fewer than [`MIN_GAMES`] pro games.
pub fn opening_timings(
    own: &[Vec<StartedItem>],
    reference: &[Vec<StartedItem>],
) -> Vec<StepTiming> {
    if reference.len() < MIN_GAMES {
        return Vec::new();
    }
    let own_steps = steps_by_key(own);
    let mut timings: Vec<StepTiming> = standard_steps(reference)
        .into_iter()
        .map(|(key, items)| {
            let reference = spread(&items);
            let own = own_steps
                .get(&key)
                .filter(|items| items.len() >= MIN_GAMES)
                .map(|items| spread(items));
            let is_late = own
                .as_ref()
                .is_some_and(|own| own.median_seconds > reference.high_seconds);
            StepTiming {
                name: key.name,
                nth: key.nth,
                kind: ItemKind::of(items[0]),
                reference,
                own,
                is_late,
            }
        })
        .collect();
    timings.sort_by(|a, b| {
        a.reference
            .median_seconds
            .total_cmp(&b.reference.median_seconds)
    });
    timings
}

/// The index of the pro game whose opening is closest to all the others; `None` with fewer
/// than [`MIN_GAMES`] games.
pub fn most_typical(reference: &[Vec<StartedItem>]) -> Option<usize> {
    if reference.len() < MIN_GAMES {
        return None;
    }
    let keys: Vec<StepKey> = standard_steps(reference).into_keys().collect();
    let starts: Vec<HashMap<StepKey, f64>> =
        reference.iter().map(|items| step_starts(items)).collect();
    (0..starts.len()).min_by(|&a, &b| {
        let total = |index: usize| -> f64 {
            starts
                .iter()
                .map(|other| distance(&starts[index], other, &keys))
                .sum()
        };
        total(a).total_cmp(&total(b))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct StepKey {
    name: &'static str,
    nth: usize,
}

/// Each game's items under their step keys; items that are no step (a later unit) left out.
fn keyed(items: &[StartedItem]) -> Vec<(StepKey, &StartedItem)> {
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    items
        .iter()
        .filter_map(|item| {
            let nth = counts.entry(item.name).or_default();
            *nth += 1;
            let is_step = *nth == 1 || ItemKind::of(item) == ItemKind::Structure;
            is_step.then_some((
                StepKey {
                    name: item.name,
                    nth: *nth,
                },
                item,
            ))
        })
        .collect()
}

fn steps_by_key(games: &[Vec<StartedItem>]) -> HashMap<StepKey, Vec<&StartedItem>> {
    let mut by_key: HashMap<StepKey, Vec<&StartedItem>> = HashMap::new();
    for items in games {
        for (key, item) in keyed(items) {
            by_key.entry(key).or_default().push(item);
        }
    }
    by_key
}

/// The steps at least [`MIN_STEP_SHARE`] of the games made, with their items.
fn standard_steps(games: &[Vec<StartedItem>]) -> HashMap<StepKey, Vec<&StartedItem>> {
    let needed = (games.len() as f64 * MIN_STEP_SHARE).ceil() as usize;
    let mut steps = steps_by_key(games);
    steps.retain(|_, items| items.len() >= needed);
    steps
}

fn spread(items: &[&StartedItem]) -> StepSpread {
    let mut starts: Vec<f64> = items.iter().map(|item| item.start_seconds).collect();
    starts.sort_by(f64::total_cmp);
    let mut supplies: Vec<u32> = items.iter().map(|item| item.supply).collect();
    supplies.sort_unstable();
    StepSpread {
        median_seconds: quantile(&starts, 0.5),
        low_seconds: quantile(&starts, 0.25),
        high_seconds: quantile(&starts, 0.75),
        median_supply: supplies[supplies.len() / 2],
        games: items.len(),
    }
}

/// Linear between the nearest ranks, as the benchmarks' bands; `sorted` is not empty.
fn quantile(sorted: &[f64], share: f64) -> f64 {
    let position = share * (sorted.len() - 1) as f64;
    let below = position.floor() as usize;
    let above = position.ceil() as usize;
    sorted[below] + (sorted[above] - sorted[below]) * (position - below as f64)
}

fn step_starts(items: &[StartedItem]) -> HashMap<StepKey, f64> {
    keyed(items)
        .into_iter()
        .map(|(key, item)| (key, item.start_seconds))
        .collect()
}

/// Mean gap over the standard steps, a step only one game made counting as
/// [`MISSING_STEP_SECONDS`].
fn distance(a: &HashMap<StepKey, f64>, b: &HashMap<StepKey, f64>, keys: &[StepKey]) -> f64 {
    let total: f64 = keys
        .iter()
        .map(|key| match (a.get(key), b.get(key)) {
            (Some(first), Some(second)) => (first - second).abs(),
            (None, None) => 0.0,
            _ => MISSING_STEP_SECONDS,
        })
        .sum();
    total / keys.len().max(1) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &'static str, start_seconds: f64) -> StartedItem {
        StartedItem {
            name,
            start_seconds,
            is_estimated: false,
            is_research: false,
            supply: 0,
        }
    }

    /// A Pylon, a Gateway and a second Gateway, `offset` seconds after the usual times.
    fn opening(offset: f64) -> Vec<StartedItem> {
        vec![
            item("Pylon", 20.0 + offset),
            item("Gateway", 40.0 + offset),
            item("Gateway", 90.0 + offset),
        ]
    }

    fn step<'a>(timings: &'a [StepTiming], name: &str, nth: usize) -> &'a StepTiming {
        timings
            .iter()
            .find(|timing| timing.name == name && timing.nth == nth)
            .unwrap()
    }

    #[test]
    fn steps_are_ordered_by_the_pros_median_start_with_their_middle_half() {
        let reference: Vec<_> = [0.0, 2.0, 4.0, 6.0, 8.0].map(opening).into();
        let timings = opening_timings(&[], &reference);
        let names: Vec<_> = timings
            .iter()
            .map(|timing| (timing.name, timing.nth))
            .collect();
        assert_eq!(names, [("Pylon", 1), ("Gateway", 1), ("Gateway", 2)]);
        let gateway = &step(&timings, "Gateway", 2).reference;
        assert_eq!(
            (
                gateway.median_seconds,
                gateway.low_seconds,
                gateway.high_seconds
            ),
            (94.0, 92.0, 96.0)
        );
    }

    #[test]
    fn a_step_fewer_than_half_the_pros_made_is_left_out() {
        let mut reference: Vec<_> = [0.0; 5].map(opening).into();
        reference[0].push(item("Forge", 100.0));
        reference[1].push(item("Forge", 100.0));
        assert!(
            opening_timings(&[], &reference)
                .iter()
                .all(|timing| timing.name != "Forge")
        );
        reference[2].push(item("Forge", 100.0));
        assert!(
            opening_timings(&[], &reference)
                .iter()
                .any(|timing| timing.name == "Forge")
        );
    }

    #[test]
    fn only_the_first_of_a_unit_is_a_step() {
        let with_zealots = |offset: f64| {
            let mut items = opening(offset);
            items.extend([item("Zealot", 100.0), item("Zealot", 110.0)]);
            items
        };
        let reference: Vec<_> = [0.0; 5].map(with_zealots).into();
        let zealots: Vec<_> = opening_timings(&[], &reference)
            .into_iter()
            .filter(|timing| timing.name == "Zealot")
            .map(|timing| timing.nth)
            .collect();
        assert_eq!(zealots, [1]);
    }

    #[test]
    fn own_steps_past_the_pros_middle_half_are_late() {
        let reference: Vec<_> = [0.0, 2.0, 4.0, 6.0, 8.0].map(opening).into();
        let mut own: Vec<_> = [30.0; 5].map(opening).into();
        // The owner's Pylon is on time; only the Gateways are late.
        for items in &mut own {
            items[0].start_seconds = 24.0;
        }
        let timings = opening_timings(&own, &reference);
        assert!(!step(&timings, "Pylon", 1).is_late);
        assert!(step(&timings, "Gateway", 2).is_late);
    }

    #[test]
    fn few_own_games_give_no_own_timing() {
        let reference: Vec<_> = [0.0; 5].map(opening).into();
        let own: Vec<_> = [0.0; 4].map(opening).into();
        let timings = opening_timings(&own, &reference);
        assert!(
            timings
                .iter()
                .all(|timing| timing.own.is_none() && !timing.is_late)
        );
    }

    #[test]
    fn too_few_pro_games_give_nothing() {
        let reference: Vec<_> = [0.0; 4].map(opening).into();
        assert!(opening_timings(&[], &reference).is_empty());
        assert_eq!(most_typical(&reference), None);
    }

    #[test]
    fn the_most_typical_game_is_the_one_closest_to_the_rest() {
        let mut reference: Vec<_> = [0.0, 40.0, 3.0, -2.0, 1.0].map(opening).into();
        // A game that skipped the second Gateway is far from the rest, however on time.
        reference[2].pop();
        assert_eq!(most_typical(&reference), Some(4));
    }
}
