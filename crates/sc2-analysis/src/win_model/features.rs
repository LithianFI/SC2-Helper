//! What the win model sees at each stats snapshot: one player's figures minus the other's.
//!
//! Every feature flips sign when the players swap, and the model has no intercept, so the two
//! players' chances always add up to one and either player's view can be trained on.

use crate::review::{by_player, invested};
use sc2_model::{GameLoop, GameResult, Replay, StatsSnapshot};
use std::collections::BTreeMap;

pub const FEATURE_COUNT: usize = 11;
/// Bump when the features change: weights fitted to other features are then ignored.
pub const FEATURE_VERSION: u32 = 1;
/// For reports, in feature order.
pub const FEATURE_NAMES: [&str; FEATURE_COUNT] = [
    "Lead",
    "Lead × game time",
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

pub type Features = [f64; FEATURE_COUNT];

/// Resources and supply in these units keep the weights readable and the fit well scaled.
const RESOURCES: f64 = 1000.0;
const WORKERS: f64 = 10.0;
const SUPPLY: f64 = 10.0;
/// The lead counts for more as the game goes on; this is where the interaction reaches 1.
const LATE_SECONDS: f64 = 600.0;
/// Added to the shares' totals so that small early numbers don't make huge shares: one more
/// worker at 12 against 12 is not a 4 % edge worth trusting.
const LEAD_SHARE_SMOOTHING: f64 = 2000.0;
const ARMY_SHARE_SMOOTHING: f64 = 1000.0;
const WORKER_SHARE_SMOOTHING: f64 = 12.0;

/// A game's features over time, from one player's view.
#[derive(Debug, Clone, PartialEq)]
pub struct GameFeatures {
    pub player_id: u8,
    /// One per snapshot time both players have.
    pub points: Vec<(GameLoop, Features)>,
}

/// From `player_id`'s view; `None` outside 1v1s, or when the player is not in the game.
pub fn game_features(replay: &Replay, player_id: u8) -> Option<GameFeatures> {
    let opponent = one_opponent(replay, player_id)?;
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
                features(mine, theirs, (*my_invested, *their_invested), seconds),
            ))
        })
        .collect();
    Some(GameFeatures { player_id, points })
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

fn features(
    mine: &StatsSnapshot,
    theirs: &StatsSnapshot,
    (my_invested, their_invested): (i32, i32),
    seconds: f64,
) -> Features {
    let difference = |value: fn(&StatsSnapshot) -> i32| f64::from(value(mine) - value(theirs));
    let total =
        |value: fn(&StatsSnapshot) -> i32| f64::from(value(mine).max(0) + value(theirs).max(0));
    let lead = f64::from(my_invested - their_invested);
    let invested_total = f64::from(my_invested.max(0) + their_invested.max(0));
    let army = difference(|stats| stats.army_value);
    let workers = difference(|stats| stats.workers_active);
    let income = difference(|stats| stats.minerals_per_minute + stats.vespene_per_minute);
    let bank = difference(|stats| stats.minerals + stats.vespene);
    let supply = difference(|stats| stats.supply_used);
    let trade = difference(|stats| stats.army_killed - stats.army_lost);
    [
        lead / RESOURCES,
        lead / RESOURCES * (seconds / LATE_SECONDS),
        lead / (invested_total + LEAD_SHARE_SMOOTHING),
        army / RESOURCES,
        army / (total(|stats| stats.army_value) + ARMY_SHARE_SMOOTHING),
        workers / WORKERS,
        workers / (total(|stats| stats.workers_active) + WORKER_SHARE_SMOOTHING),
        income / RESOURCES,
        bank / RESOURCES,
        supply / SUPPLY,
        trade / RESOURCES,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc2_model::{Player, Race, ToonHandle};

    fn player(player_id: u8, result: GameResult) -> Player {
        Player {
            player_id,
            user_id: None,
            name: format!("p{player_id}"),
            clan_tag: None,
            race: Race::Protoss,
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
            players: vec![player(1, GameResult::Win), player(2, GameResult::Loss)],
            builds: vec![],
            stats: vec![
                snapshot(1, 160, 20, 500),
                snapshot(2, 160, 16, 300),
                snapshot(1, 320, 24, 800),
            ],
            units: vec![],
            commands: vec![],
            actions: vec![],
        }
    }

    #[test]
    fn swapping_the_players_flips_every_feature() {
        let replay = replay();
        let first = game_features(&replay, 1).unwrap();
        let second = game_features(&replay, 2).unwrap();
        for ((_, mine), (_, theirs)) in first.points.iter().zip(&second.points) {
            for (a, b) in mine.iter().zip(theirs) {
                assert!((a + b).abs() < 1e-12, "{a} vs {b}");
            }
        }
    }

    #[test]
    fn only_times_both_players_have_are_points() {
        let features = game_features(&replay(), 1).unwrap();
        assert_eq!(features.points.len(), 1);
        let (at, values) = features.points[0];
        assert_eq!(at, GameLoop(160));
        assert_eq!((values[3], values[5]), (0.2, 0.4));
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
