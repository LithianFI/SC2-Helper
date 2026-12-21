//! Two builds compared item by item (sides A and B, as the compare page names them): which
//! items line up, where the builds went different ways, and where one fell behind the other.
//!
//! Items pair up by name and order: A's second Gateway with B's second Gateway, however far
//! apart. "Fell behind" paces by milestones only, until the builds split: the first of each
//! structure and research, and every town hall. A fifth Gateway or a fourth gas is a choice, and
//! pairing the nth of them made gaps of minutes; defensive structures answer the opponent.

use crate::StartedItem;
use crate::build_times::{STRUCTURE_MORPHS, STRUCTURES};
use crate::period::Period;
use crate::turn_context::{MacroSide, macro_side};
use sc2_model::{GameLoop, Replay, StatsSnapshot};
use std::collections::HashMap;

/// The nth of these is a milestone too: a later base is a slower build.
const TOWN_HALLS: &[&str] = &["Nexus", "CommandCenter", "Hatchery"];
/// Built in answer to the opponent, so their timing doesn't pace a build.
const DEFENSIVE: &[&str] = &[
    "PhotonCannon",
    "ShieldBattery",
    "Bunker",
    "MissileTurret",
    "SensorTower",
    "SpineCrawler",
    "SporeCrawler",
];
/// Less than this is ordinary game-to-game drift, not falling behind.
const MIN_LOST_SECONDS: f64 = 15.0;
/// A gap that moved less than this between two points held steady there.
const STEADY_SECONDS: f64 = 5.0;

/// One side's build: its started items by start time, and how long its game lasted.
#[derive(Debug, Clone, Copy)]
pub struct BuildSide<'a> {
    pub items: &'a [StartedItem],
    pub game_seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    A,
    B,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Structure,
    Research,
    Unit,
}

impl ItemKind {
    pub(crate) fn of(item: &StartedItem) -> Self {
        if item.is_research {
            Self::Research
        } else if STRUCTURES.contains(&item.name) || STRUCTURE_MORPHS.contains(&item.name) {
            Self::Structure
        } else {
            Self::Unit
        }
    }
}

/// The nth of an item on each side; `None` where that side made fewer.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffRow {
    pub name: &'static str,
    pub kind: ItemKind,
    pub a: Option<StartedItem>,
    pub b: Option<StartedItem>,
}

/// The first item each side made that the other never did, both games still running.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildSplit {
    pub at_seconds: f64,
    pub a_only: Option<StartedItem>,
    pub b_only: Option<StartedItem>,
}

/// Where one side lost the most time against the other between two paired structures.
#[derive(Debug, Clone, PartialEq)]
pub struct FellBehind {
    pub side: Side,
    pub lost_seconds: f64,
    /// The pair the gap grew from; `None` for the game's start.
    pub from: Option<&'static str>,
    pub to: &'static str,
    /// The span between the two pairs on each side's own clock.
    pub a_window: (f64, f64),
    pub b_window: (f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct BuildDiff {
    /// By the earlier of the two start times.
    pub rows: Vec<DiffRow>,
    pub split: Option<BuildSplit>,
    pub fell_behind: Option<FellBehind>,
}

pub fn build_diff(a: BuildSide, b: BuildSide) -> BuildDiff {
    let rows = paired_rows(a.items, b.items);
    // Different units from the same tech (Void Rays, Phoenixes) leave the pace comparable.
    let tech_split = split(a, b, |item| ItemKind::of(item) != ItemKind::Unit);
    let same_tech_until = tech_split.map_or(f64::INFINITY, |split| split.at_seconds);
    BuildDiff {
        fell_behind: fell_behind(&rows, same_tech_until),
        split: split(a, b, |_| true),
        rows,
    }
}

/// Pairs the nth of each name on both sides.
fn paired_rows(a: &[StartedItem], b: &[StartedItem]) -> Vec<DiffRow> {
    let mut b_by_name: HashMap<&str, Vec<&StartedItem>> = HashMap::new();
    for item in b {
        b_by_name.entry(item.name).or_default().push(item);
    }
    let mut a_seen: HashMap<&str, usize> = HashMap::new();
    let mut rows: Vec<DiffRow> = a
        .iter()
        .map(|item| {
            let nth = a_seen.entry(item.name).or_default();
            let paired = b_by_name.get(item.name).and_then(|items| items.get(*nth));
            *nth += 1;
            DiffRow {
                name: item.name,
                kind: ItemKind::of(item),
                a: Some(item.clone()),
                b: paired.map(|&item| item.clone()),
            }
        })
        .collect();
    // B's items past A's count of that name; `a_seen` counts down to them.
    rows.extend(b.iter().filter_map(|item| {
        let left_to_pair = a_seen.entry(item.name).or_default();
        if *left_to_pair > 0 {
            *left_to_pair -= 1;
            return None;
        }
        Some(DiffRow {
            name: item.name,
            kind: ItemKind::of(item),
            a: None,
            b: Some(item.clone()),
        })
    }));
    rows.sort_by(|first, second| earliest(first).total_cmp(&earliest(second)));
    rows
}

fn earliest(row: &DiffRow) -> f64 {
    [&row.a, &row.b]
        .into_iter()
        .flatten()
        .map(|item| item.start_seconds)
        .fold(f64::INFINITY, f64::min)
}

/// The first split among items `counts` lets through.
fn split(a: BuildSide, b: BuildSide, counts: fn(&StartedItem) -> bool) -> Option<BuildSplit> {
    let both_running = a.game_seconds.min(b.game_seconds);
    let first_only = |own: &[StartedItem], other: &[StartedItem]| {
        own.iter()
            .filter(|item| counts(item) && item.start_seconds <= both_running)
            .find(|item| !other.iter().any(|theirs| theirs.name == item.name))
            .cloned()
    };
    let a_only = first_only(a.items, b.items);
    let b_only = first_only(b.items, a.items);
    let at_seconds = [&a_only, &b_only]
        .into_iter()
        .flatten()
        .map(|item| item.start_seconds)
        .reduce(f64::min)?;
    Some(BuildSplit {
        at_seconds,
        a_only,
        b_only,
    })
}

/// A paired milestone, or the game's start (no name, both at 0).
struct PacePoint {
    name: Option<&'static str>,
    a: f64,
    b: f64,
}

impl PacePoint {
    /// How far B is behind A here; negative when A is behind.
    fn b_behind(&self) -> f64 {
        self.b - self.a
    }
}

/// Milestones both sides reached, the first of them before `until`, by A's time.
fn pace_points(rows: &[DiffRow], until: f64) -> Vec<PacePoint> {
    let start = PacePoint {
        name: None,
        a: 0.0,
        b: 0.0,
    };
    let mut seen: Vec<&str> = Vec::new();
    let paired = rows.iter().filter_map(|row| {
        // Rows of a name keep their order, so its first row holds the first of both sides.
        let is_first = !seen.contains(&row.name);
        seen.push(row.name);
        let (a, b) = (row.a.as_ref()?, row.b.as_ref()?);
        let is_milestone = match row.kind {
            ItemKind::Research => true,
            ItemKind::Structure => {
                !DEFENSIVE.contains(&row.name) && (is_first || TOWN_HALLS.contains(&row.name))
            }
            ItemKind::Unit => false,
        };
        (is_milestone && earliest(row) < until).then_some(PacePoint {
            name: Some(row.name),
            a: a.start_seconds,
            b: b.start_seconds,
        })
    });
    let mut points: Vec<PacePoint> = std::iter::once(start).chain(paired).collect();
    points.sort_by(|first, second| first.a.total_cmp(&second.a));
    points
}

/// The biggest change in the gap between an earlier point and a later one, either way; the
/// window then starts at the last point the gap still stood near where it was.
fn fell_behind(rows: &[DiffRow], until: f64) -> Option<FellBehind> {
    let points = pace_points(rows, until);
    let (from, to, change) = biggest_change(&points)?;
    let direction = change.signum();
    let from = (from..to)
        .rev()
        .filter(|&index| is_forward(&points[index], &points[to]))
        .find(|&index| {
            (points[index].b_behind() - points[from].b_behind()) * direction <= STEADY_SECONDS
        })
        .unwrap_or(from);
    let lost_seconds = (points[to].b_behind() - points[from].b_behind()).abs();
    if lost_seconds < MIN_LOST_SECONDS {
        return None;
    }
    let (from, to) = (&points[from], &points[to]);
    Some(FellBehind {
        side: if direction > 0.0 { Side::B } else { Side::A },
        lost_seconds,
        from: from.name,
        to: to.name?,
        a_window: (from.a, to.a),
        b_window: (from.b, to.b),
    })
}

/// Both sides reached `to` after `from`, so the span is a window on both clocks.
fn is_forward(from: &PacePoint, to: &PacePoint) -> bool {
    from.a < to.a && from.b < to.b
}

/// (from, to, change in how far B is behind) with the largest change either way.
fn biggest_change(points: &[PacePoint]) -> Option<(usize, usize, f64)> {
    let mut best: Option<(usize, usize, f64)> = None;
    for to in 1..points.len() {
        for from in (0..to).filter(|&from| is_forward(&points[from], &points[to])) {
            let change = points[to].b_behind() - points[from].b_behind();
            if best.is_none_or(|(_, _, most)| change.abs() > most.abs()) {
                best = Some((from, to, change));
            }
        }
    }
    best
}

/// What each side's macro looked like while one fell behind, each in its own window.
#[derive(Debug, Clone, PartialEq)]
pub struct PaceContext {
    pub a: PaceSide,
    pub b: PaceSide,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PaceSide {
    /// Supply blocked and production idle within the window; workers and bases at its start.
    pub macro_side: MacroSide,
    /// Minerals and gas banked, averaged over the window's stats snapshots.
    pub average_bank: Option<i32>,
}

/// `a` and `b` are each side's replay and player.
pub fn pace_context(a: (&Replay, u8), b: (&Replay, u8), behind: &FellBehind) -> PaceContext {
    PaceContext {
        a: pace_side(a.0, a.1, behind.a_window),
        b: pace_side(b.0, b.1, behind.b_window),
    }
}

fn pace_side(replay: &Replay, player_id: u8, (start, end): (f64, f64)) -> PaceSide {
    let window = Period::new(GameLoop::from_seconds(start), GameLoop::from_seconds(end));
    let banks: Vec<i32> = snapshots_within(&replay.stats, player_id, window)
        .map(|snapshot| snapshot.minerals + snapshot.vespene)
        .collect();
    PaceSide {
        macro_side: macro_side(replay, player_id, window, window.start, window.end),
        average_bank: (!banks.is_empty()).then(|| banks.iter().sum::<i32>() / banks.len() as i32),
    }
}

fn snapshots_within(
    stats: &[StatsSnapshot],
    player_id: u8,
    window: Period,
) -> impl Iterator<Item = &StatsSnapshot> {
    stats.iter().filter(move |snapshot| {
        snapshot.player_id == player_id && window.start <= snapshot.at && snapshot.at < window.end
    })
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

    fn side(items: &[StartedItem]) -> BuildSide<'_> {
        BuildSide {
            items,
            game_seconds: 600.0,
        }
    }

    fn times(row: &DiffRow) -> (Option<f64>, Option<f64>) {
        let start = |item: &Option<StartedItem>| item.as_ref().map(|item| item.start_seconds);
        (start(&row.a), start(&row.b))
    }

    #[test]
    fn the_nth_of_a_name_pairs_with_the_nth() {
        let a = [item("Gateway", 60.0), item("Gateway", 120.0)];
        let b = [
            item("Gateway", 70.0),
            item("Gateway", 150.0),
            item("Gateway", 200.0),
        ];
        let diff = build_diff(side(&a), side(&b));
        let pairs: Vec<_> = diff.rows.iter().map(times).collect();
        assert_eq!(
            pairs,
            [
                (Some(60.0), Some(70.0)),
                (Some(120.0), Some(150.0)),
                (None, Some(200.0)),
            ]
        );
    }

    #[test]
    fn the_split_names_what_each_side_made_instead() {
        let a = [item("Gateway", 60.0), item("RoboticsFacility", 220.0)];
        let b = [item("Gateway", 62.0), item("Stargate", 230.0)];
        let split = build_diff(side(&a), side(&b)).split.unwrap();
        assert_eq!(split.at_seconds, 220.0);
        assert_eq!(split.a_only.unwrap().name, "RoboticsFacility");
        assert_eq!(split.b_only.unwrap().name, "Stargate");
    }

    #[test]
    fn more_of_the_same_item_is_no_split() {
        let a = [item("Gateway", 60.0)];
        let b = [item("Gateway", 60.0), item("Gateway", 100.0)];
        assert_eq!(build_diff(side(&a), side(&b)).split, None);
    }

    #[test]
    fn items_after_the_shorter_game_ended_are_no_split() {
        let a = [item("Gateway", 60.0), item("Stargate", 500.0)];
        let b = [item("Gateway", 60.0)];
        let short = BuildSide {
            items: &b,
            game_seconds: 400.0,
        };
        assert_eq!(build_diff(side(&a), short).split, None);
    }

    #[test]
    fn falling_behind_is_found_between_the_pairs_where_the_gap_grew() {
        let a = [
            item("Gateway", 60.0),
            item("CyberneticsCore", 100.0),
            item("Nexus", 160.0),
        ];
        let b = [
            item("Gateway", 62.0),
            item("CyberneticsCore", 104.0),
            item("Nexus", 190.0),
        ];
        let behind = build_diff(side(&a), side(&b)).fell_behind.unwrap();
        assert_eq!(behind.side, Side::B);
        assert_eq!(behind.lost_seconds, 26.0);
        assert_eq!(behind.from, Some("CyberneticsCore"));
        assert_eq!(behind.to, "Nexus");
        assert_eq!(behind.b_window, (104.0, 190.0));
    }

    #[test]
    fn a_can_be_the_side_behind() {
        let a = [item("Gateway", 80.0)];
        let b = [item("Gateway", 60.0)];
        let behind = build_diff(side(&a), side(&b)).fell_behind.unwrap();
        assert_eq!((behind.side, behind.from), (Side::A, None));
        assert_eq!(behind.lost_seconds, 20.0);
    }

    #[test]
    fn units_repeats_and_defense_do_not_set_the_pace() {
        let a = [
            item("Gateway", 40.0),
            item("Gateway", 150.0),
            item("Stalker", 150.0),
            item("ShieldBattery", 200.0),
        ];
        let b = [
            item("Gateway", 40.0),
            item("Gateway", 250.0),
            item("Stalker", 250.0),
            item("ShieldBattery", 300.0),
        ];
        assert_eq!(build_diff(side(&a), side(&b)).fell_behind, None);
    }

    #[test]
    fn every_town_hall_sets_the_pace() {
        let a = [item("Nexus", 90.0), item("Nexus", 240.0)];
        let b = [item("Nexus", 90.0), item("Nexus", 280.0)];
        let behind = build_diff(side(&a), side(&b)).fell_behind.unwrap();
        assert_eq!((behind.side, behind.lost_seconds), (Side::B, 40.0));
    }

    #[test]
    fn the_pace_is_only_read_until_the_builds_split() {
        let a = [
            item("Gateway", 40.0),
            item("Stargate", 200.0),
            item("Forge", 300.0),
        ];
        let b = [
            item("Gateway", 40.0),
            item("RoboticsFacility", 200.0),
            item("Forge", 400.0),
        ];
        assert_eq!(build_diff(side(&a), side(&b)).fell_behind, None);
    }

    #[test]
    fn different_units_from_the_same_tech_leave_the_pace_comparable() {
        let a = [
            item("Stargate", 150.0),
            item("VoidRay", 200.0),
            item("Nexus", 240.0),
        ];
        let b = [
            item("Stargate", 150.0),
            item("Phoenix", 200.0),
            item("Nexus", 300.0),
        ];
        let diff = build_diff(side(&a), side(&b));
        assert_eq!(diff.split.unwrap().a_only.unwrap().name, "VoidRay");
        assert_eq!(diff.fell_behind.unwrap().to, "Nexus");
    }

    #[test]
    fn a_window_never_runs_backwards_on_either_clock() {
        // B's Forge came before its Twilight Council, A's after: no window ends at the Forge.
        let a = [item("TwilightCouncil", 100.0), item("Forge", 160.0)];
        let b = [item("TwilightCouncil", 200.0), item("Forge", 150.0)];
        let behind = build_diff(side(&a), side(&b)).fell_behind.unwrap();
        assert_eq!(behind.to, "TwilightCouncil");
        assert_eq!(behind.b_window, (0.0, 200.0));
    }

    #[test]
    fn small_drift_is_not_falling_behind() {
        let a = [item("Gateway", 60.0), item("Nexus", 160.0)];
        let b = [item("Gateway", 60.0), item("Nexus", 170.0)];
        assert_eq!(build_diff(side(&a), side(&b)).fell_behind, None);
    }
}
