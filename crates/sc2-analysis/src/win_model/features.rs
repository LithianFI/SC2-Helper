//! What the win model sees at each stats snapshot: one player's figures minus the other's,
//! turned into the model's inputs by a [`FeatureSpec`].
//!
//! Every input flips sign when the players swap, and the model has no intercept, so the two
//! players' chances always add up to one and either player's view can be trained on.

use crate::review::{by_player, invested};
use sc2_model::{GameLoop, GameResult, Race, Replay, StatsSnapshot};
use std::collections::{BTreeMap, HashMap};

pub const BASE_COUNT: usize = 10;
/// For reports, in base order.
pub const BASE_NAMES: [&str; BASE_COUNT] = [
    "Lead",
    "Lead share",
    "Army",
    "Army share",
    "Workers",
    "Worker share",
    "Income",
    "Bank",
    "Supply",
    "Army trade",
];
const LEAD: usize = 0;
const ARMY: usize = 2;
const TRADE: usize = 9;
/// Bump when the inputs change: weights fitted to other inputs are then ignored.
pub const FEATURE_VERSION: u32 = 2;

/// Resources and supply in these units keep the weights readable and the fit well scaled.
const RESOURCES: f64 = 1000.0;
const WORKERS: f64 = 10.0;
const SUPPLY: f64 = 10.0;
/// Where the game-time interactions reach 1.
const LATE_SECONDS: f64 = 600.0;
/// Both players maxed out; late-scaling inputs reach 1 there.
const FULL_SUPPLY: f64 = 400.0;
/// Added to the shares' totals so that small early numbers don't make huge shares: one more
/// worker at 12 against 12 is not a 4 % edge worth trusting.
const LEAD_SHARE_SMOOTHING: f64 = 2000.0;
const ARMY_SHARE_SMOOTHING: f64 = 1000.0;
const WORKER_SHARE_SMOOTHING: f64 = 12.0;
/// Matchup norms by game minute; later minutes share the last one.
const NORM_MINUTES: usize = 20;
/// Norms are pulled towards zero as if this many even moments had been seen, so a minute
/// few games reached doesn't get a wild norm.
const NORM_PRIOR_MOMENTS: f64 = 50.0;
/// Race pairs whose balance gets an input of its own, as (first, second).
const RACE_PAIRS: [(Race, Race); 3] = [
    (Race::Protoss, Race::Terran),
    (Race::Protoss, Race::Zerg),
    (Race::Terran, Race::Zerg),
];

/// One snapshot's differences, kept compact: training holds millions of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawPoint {
    pub seconds: f32,
    /// In [`BASE_NAMES`] order, already scaled.
    pub base: [f32; BASE_COUNT],
    /// Both players' supply used together.
    pub supply_total: f32,
}

impl RawPoint {
    /// The same moment from the other player's view.
    pub fn flipped(&self) -> Self {
        Self {
            base: self.base.map(|value| -value),
            ..*self
        }
    }
}

/// A game's differences over time, from one player's view.
#[derive(Debug, Clone, PartialEq)]
pub struct GameFeatures {
    pub player_id: u8,
    /// The view's race, then the opponent's.
    pub races: (Race, Race),
    /// One per snapshot time both players have.
    pub points: Vec<(GameLoop, RawPoint)>,
}

/// Which inputs a model uses, beyond the base differences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FeatureSpec {
    /// The resources-invested lead alone: the baseline a fitted model has to beat.
    pub is_lead_only: bool,
    /// Differences measured against what is usual in the matchup at that minute.
    pub has_matchup_norms: bool,
    /// An input per race pair, for how the matchup itself leans.
    pub has_race_balance: bool,
    /// Every difference also times game time; otherwise only the lead.
    pub has_time_effects: bool,
    /// Lead, army and trade also times how close both players are to maxed out.
    pub has_late_scaling: bool,
}

impl FeatureSpec {
    /// The first model's inputs, in its weights' order.
    pub const V1: Self = Self {
        is_lead_only: false,
        has_matchup_norms: false,
        has_race_balance: false,
        has_time_effects: false,
        has_late_scaling: false,
    };
    /// What models of [`FEATURE_VERSION`] use: measured best on held-out games.
    pub const CURRENT: Self = Self {
        has_matchup_norms: true,
        ..Self::V1
    };
    pub const LEAD_ONLY: Self = Self {
        is_lead_only: true,
        ..Self::V1
    };

    /// Input names in order, for reports; their count is the number of weights.
    pub fn names(&self) -> Vec<String> {
        if self.is_lead_only {
            return vec![BASE_NAMES[LEAD].into()];
        }
        let mut names = Vec::new();
        for (index, name) in BASE_NAMES.iter().enumerate() {
            names.push((*name).to_owned());
            if self.has_time_effects || index == LEAD {
                names.push(format!("{name} × game time"));
            }
        }
        if self.has_late_scaling {
            names
                .extend([LEAD, ARMY, TRADE].map(|index| format!("{} × supply", BASE_NAMES[index])));
        }
        if self.has_race_balance {
            names.extend(
                RACE_PAIRS.map(|(first, second)| format!("{} vs {}", first.name(), second.name())),
            );
        }
        names
    }

    pub fn len(&self) -> usize {
        self.names().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The inputs for one moment, written into `out` (cleared first) to spare allocations.
    pub fn inputs(&self, norms: &Norms, races: (Race, Race), point: &RawPoint, out: &mut Vec<f64>) {
        out.clear();
        let mut base = point.base.map(f64::from);
        if self.has_matchup_norms {
            let norm = norms.at(races, point.seconds);
            for (value, usual) in base.iter_mut().zip(norm) {
                *value -= usual;
            }
        }
        if self.is_lead_only {
            out.push(base[LEAD]);
            return;
        }
        let time = f64::from(point.seconds) / LATE_SECONDS;
        for (index, value) in base.iter().enumerate() {
            out.push(*value);
            if self.has_time_effects || index == LEAD {
                out.push(value * time);
            }
        }
        if self.has_late_scaling {
            let fullness = f64::from(point.supply_total) / FULL_SUPPLY;
            out.extend([LEAD, ARMY, TRADE].map(|index| base[index] * fullness));
        }
        if self.has_race_balance {
            out.extend(RACE_PAIRS.map(|pair| race_balance(races, pair)));
        }
    }
}

/// +1 when the view plays the pair's first race against its second, −1 the other way round.
fn race_balance(races: (Race, Race), (first, second): (Race, Race)) -> f64 {
    if races == (first, second) {
        1.0
    } else if races == (second, first) {
        -1.0
    } else {
        0.0
    }
}

/// What is usual in each matchup at each minute, from each race's view; the other race's view
/// is the negation, and mirrors are even by symmetry.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Norms {
    by_races: HashMap<(Race, Race), Vec<[f64; BASE_COUNT]>>,
}

type NormSums = Vec<([f64; BASE_COUNT], f64)>;

impl Norms {
    /// Learned from moments with the races of their view, each counted from both views.
    pub fn learn(moments: impl IntoIterator<Item = ((Race, Race), RawPoint)>) -> Self {
        let mut sums: HashMap<(Race, Race), NormSums> = HashMap::new();
        for ((own, other), point) in moments {
            if own == Race::Unknown || other == Race::Unknown {
                continue;
            }
            add_moment(&mut sums, (own, other), &point);
            add_moment(&mut sums, (other, own), &point.flipped());
        }
        let by_races = sums
            .into_iter()
            .map(|(races, minutes)| {
                let means = minutes
                    .into_iter()
                    .map(|(total, count)| total.map(|sum| sum / (count + NORM_PRIOR_MOMENTS)))
                    .collect();
                (races, means)
            })
            .collect();
        Self { by_races }
    }

    /// Zero for a matchup never seen.
    pub fn at(&self, races: (Race, Race), seconds: f32) -> [f64; BASE_COUNT] {
        self.by_races
            .get(&races)
            .map_or([0.0; BASE_COUNT], |minutes| minutes[minute_index(seconds)])
    }

    /// Every (races, minute, values) entry, for saving.
    pub fn entries(&self) -> impl Iterator<Item = ((Race, Race), usize, &[f64; BASE_COUNT])> {
        self.by_races.iter().flat_map(|(races, minutes)| {
            minutes
                .iter()
                .enumerate()
                .map(move |(minute, values)| (*races, minute, values))
        })
    }

    /// Rebuilds norms from [`Norms::entries`]; `None` if a matchup's minutes are incomplete.
    pub fn from_entries(
        entries: impl IntoIterator<Item = ((Race, Race), usize, [f64; BASE_COUNT])>,
    ) -> Option<Self> {
        let mut by_races: HashMap<(Race, Race), Vec<Option<[f64; BASE_COUNT]>>> = HashMap::new();
        for (races, minute, values) in entries {
            let minutes = by_races
                .entry(races)
                .or_insert_with(|| vec![None; NORM_MINUTES]);
            *minutes.get_mut(minute)? = Some(values);
        }
        let by_races = by_races
            .into_iter()
            .map(|(races, minutes)| Some((races, minutes.into_iter().collect::<Option<_>>()?)))
            .collect::<Option<_>>()?;
        Some(Self { by_races })
    }
}

fn add_moment(sums: &mut HashMap<(Race, Race), NormSums>, races: (Race, Race), point: &RawPoint) {
    let minutes = sums
        .entry(races)
        .or_insert_with(|| vec![([0.0; BASE_COUNT], 0.0); NORM_MINUTES]);
    let (total, count) = &mut minutes[minute_index(point.seconds)];
    for (sum, value) in total.iter_mut().zip(point.base) {
        *sum += f64::from(value);
    }
    *count += 1.0;
}

fn minute_index(seconds: f32) -> usize {
    ((seconds / 60.0) as usize).min(NORM_MINUTES - 1)
}

/// From `player_id`'s view; `None` outside 1v1s, or when the player is not in the game.
pub fn game_features(replay: &Replay, player_id: u8) -> Option<GameFeatures> {
    let opponent = one_opponent(replay, player_id)?;
    let race_of = |id: u8| {
        replay
            .players
            .iter()
            .find(|player| player.player_id == id)
            .map(|player| player.race)
    };
    let players = by_player(&replay.stats);
    let own = with_invested(players.get(&player_id)?);
    let other = with_invested(players.get(&opponent)?);
    let points = own
        .iter()
        .filter_map(|(at, (mine, my_invested))| {
            let (theirs, their_invested) = other.get(at)?;
            let seconds = GameLoop(*at).as_seconds();
            Some((
                GameLoop(*at),
                raw_point(mine, theirs, (*my_invested, *their_invested), seconds),
            ))
        })
        .collect();
    Some(GameFeatures {
        player_id,
        races: (race_of(player_id)?, race_of(opponent)?),
        points,
    })
}

/// Whether `player_id` won; `None` for ties, undecided games and games outside 1v1s.
pub fn won(replay: &Replay, player_id: u8) -> Option<bool> {
    one_opponent(replay, player_id)?;
    let player = replay
        .players
        .iter()
        .find(|player| player.player_id == player_id)?;
    match player.result {
        GameResult::Win => Some(true),
        GameResult::Loss => Some(false),
        _ => None,
    }
}

/// The other player of a 1v1, on another team.
fn one_opponent(replay: &Replay, player_id: u8) -> Option<u8> {
    let [first, second] = &replay.players[..] else {
        return None;
    };
    if first.team == second.team {
        return None;
    }
    match player_id {
        id if id == first.player_id => Some(second.player_id),
        id if id == second.player_id => Some(first.player_id),
        _ => None,
    }
}

fn with_invested<'a>(snapshots: &[&'a StatsSnapshot]) -> BTreeMap<u32, (&'a StatsSnapshot, i32)> {
    snapshots
        .iter()
        .zip(invested(snapshots))
        .map(|(snapshot, invested)| (snapshot.at.0, (*snapshot, invested)))
        .collect()
}

fn raw_point(
    mine: &StatsSnapshot,
    theirs: &StatsSnapshot,
    (my_invested, their_invested): (i32, i32),
    seconds: f64,
) -> RawPoint {
    let difference = |value: fn(&StatsSnapshot) -> i32| f64::from(value(mine) - value(theirs));
    let total =
        |value: fn(&StatsSnapshot) -> i32| f64::from(value(mine).max(0) + value(theirs).max(0));
    let lead = f64::from(my_invested - their_invested);
    let invested_total = f64::from(my_invested.max(0) + their_invested.max(0));
    let army = difference(|stats| stats.army_value);
    let workers = difference(|stats| stats.workers_active);
    let base = [
        lead / RESOURCES,
        lead / (invested_total + LEAD_SHARE_SMOOTHING),
        army / RESOURCES,
        army / (total(|stats| stats.army_value) + ARMY_SHARE_SMOOTHING),
        workers / WORKERS,
        workers / (total(|stats| stats.workers_active) + WORKER_SHARE_SMOOTHING),
        difference(|stats| stats.minerals_per_minute + stats.vespene_per_minute) / RESOURCES,
        difference(|stats| stats.minerals + stats.vespene) / RESOURCES,
        difference(|stats| stats.supply_used) / SUPPLY,
        difference(|stats| stats.army_killed - stats.army_lost) / RESOURCES,
    ];
    RawPoint {
        seconds: seconds as f32,
        base: base.map(|value| value as f32),
        supply_total: (mine.supply_used + theirs.supply_used) as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::{Player, ToonHandle};

    const ALL: FeatureSpec = FeatureSpec {
        is_lead_only: false,
        has_matchup_norms: true,
        has_race_balance: true,
        has_time_effects: true,
        has_late_scaling: true,
    };

    fn player(player_id: u8, race: Race, result: GameResult) -> Player {
        Player {
            player_id,
            user_id: None,
            name: format!("p{player_id}"),
            clan_tag: None,
            race,
            result,
            team: player_id,
            toon: ToonHandle {
                region: 2,
                realm: 1,
                id: u64::from(player_id),
            },
            is_human: true,
            mmr: None,
        }
    }

    fn snapshot(player_id: u8, at: u32, workers: i32, army: i32) -> StatsSnapshot {
        StatsSnapshot {
            at: GameLoop(at),
            player_id,
            minerals: 100,
            vespene: 0,
            minerals_per_minute: 600,
            vespene_per_minute: 0,
            workers_active: workers,
            supply_used: workers + army / 100,
            supply_cap: 200,
            army_value: army,
            resources_lost: 0,
            resources_killed: 0,
            army_lost: 0,
            army_killed: 0,
        }
    }

    fn replay() -> Replay {
        Replay {
            map: "Test LE".into(),
            ended_at_unix: 0,
            game_build: 98745,
            duration: GameLoop(2000),
            players: vec![
                player(1, Race::Protoss, GameResult::Win),
                player(2, Race::Zerg, GameResult::Loss),
            ],
            builds: vec![],
            stats: vec![
                snapshot(1, 160, 20, 500),
                snapshot(2, 160, 16, 300),
                snapshot(1, 320, 24, 800),
            ],
            units: vec![],
            commands: vec![],
            actions: vec![],
            map_record: Default::default(),
        }
    }

    fn inputs(spec: FeatureSpec, norms: &Norms, features: &GameFeatures) -> Vec<Vec<f64>> {
        features
            .points
            .iter()
            .map(|(_, point)| {
                let mut out = Vec::new();
                spec.inputs(norms, features.races, point, &mut out);
                out
            })
            .collect()
    }

    #[test]
    fn swapping_the_players_flips_every_input() {
        let replay = replay();
        let first = game_features(&replay, 1).unwrap();
        let second = game_features(&replay, 2).unwrap();
        let norms = Norms::learn([(first.races, first.points[0].1)]);
        for spec in [FeatureSpec::V1, ALL] {
            let theirs = inputs(spec, &norms, &second);
            for (mine, theirs) in inputs(spec, &norms, &first).iter().zip(&theirs) {
                assert_eq!(mine.len(), spec.len());
                for (a, b) in mine.iter().zip(theirs) {
                    assert!((a + b).abs() < 1e-6, "{spec:?}: {a} vs {b}");
                }
            }
        }
    }

    #[test]
    fn only_times_both_players_have_are_points() {
        let features = game_features(&replay(), 1).unwrap();
        assert_eq!(features.races, (Race::Protoss, Race::Zerg));
        assert_eq!(features.points.len(), 1);
        let (at, point) = features.points[0];
        assert_eq!(at, GameLoop(160));
        assert_eq!((point.base[ARMY], point.base[4]), (0.2, 0.4));
    }

    #[test]
    fn v1_inputs_keep_the_first_models_order() {
        let names = FeatureSpec::V1.names();
        assert_eq!(names.len(), 11);
        assert_eq!(
            (names[0].as_str(), names[1].as_str(), names[2].as_str()),
            ("Lead", "Lead × game time", "Lead share")
        );
        assert_eq!(names[10], "Army trade");
    }

    #[test]
    fn norms_take_what_is_usual_out_and_mirrors_are_even() {
        let point = |workers: f32| RawPoint {
            seconds: 90.0,
            base: [0.0, 0.0, 0.0, 0.0, workers, 0.0, 0.0, 0.0, 0.0, 0.0],
            supply_total: 40.0,
        };
        let zerg_ahead = std::iter::repeat_n(((Race::Protoss, Race::Zerg), point(-0.4)), 200);
        let mirror = std::iter::repeat_n(((Race::Protoss, Race::Protoss), point(0.4)), 200);
        let norms = Norms::learn(zerg_ahead.chain(mirror));
        let usual = norms.at((Race::Protoss, Race::Zerg), 90.0)[4];
        // 200 moments against the prior of 50: four fifths of the way to −0.4.
        assert!((usual + 0.32).abs() < 1e-6, "{usual}");
        assert!((norms.at((Race::Zerg, Race::Protoss), 90.0)[4] + usual).abs() < 1e-12);
        assert_eq!(norms.at((Race::Protoss, Race::Protoss), 90.0)[4], 0.0);
        let saved: Vec<_> = norms
            .entries()
            .map(|(races, minute, values)| (races, minute, *values))
            .collect();
        assert_eq!(Norms::from_entries(saved), Some(norms));
    }

    #[test]
    fn results_are_labels_only_for_wins_and_losses_in_1v1s() {
        let mut replay = replay();
        assert_eq!(
            (won(&replay, 1), won(&replay, 2)),
            (Some(true), Some(false))
        );
        replay.players[0].result = GameResult::Tie;
        assert_eq!(won(&replay, 1), None);
        replay.players[1].team = replay.players[0].team;
        assert!(game_features(&replay, 1).is_none());
    }
}
