//! The moment a game turned: the last time the lead was on the losing side before the result's
//! side pulled clear, and what happened then.
//!
//! The lead is resources invested and still alive, one team minus the other: income collected
//! (integrated from the snapshots' collection rates) minus what is banked and what was lost.
//! That counts tech, upgrades and static defence without a cost table, which army value and
//! worker counts alone don't: with those, a Stargate opening looked a minute "behind" a
//! droning Zerg.
//!
//! Over a player's last 30 games this found a mid-game fight in most losses, rather than the
//! final collapse the biggest drop in the lead pointed at.

use crate::fights::Fight;
use crate::period::Period;
use crate::turn_context::{FightContext, MacroContext, fight_context, macro_context};
use sc2_model::{GameLoop, Replay, StatsSnapshot};
use std::collections::BTreeMap;

/// Crossings before this are opening noise: a Hatchery first or a gas first swings a few
/// hundred resources either way.
const EARLY_SECONDS: f64 = 180.0;
/// A lead this large settles the game; a crossing that never reaches it was a close game.
const DECISIVE_LEAD: i32 = 1000;
/// A fight starting this soon before the crossing can still be what caused it: the snapshots
/// are ~7 s apart.
const FIGHT_SLACK_SECONDS: f64 = 10.0;
/// Fights count lost workers at their cost, the same for every race and patch. Army losses
/// alone called a fight that cost 18 Probes a win.
const WORKER_COST: i32 = 50;
/// How far before the crossing the turn's window starts, for income, supply blocks and idle
/// production: falling behind builds up before the lead crosses.
const LOOKBACK_SECONDS: f64 = 60.0;

#[derive(Debug, Clone, PartialEq)]
pub struct TurningPoint {
    /// The last moment the lead was not on the winning side.
    pub at: GameLoop,
    /// `at` fell before the opening was over: the winning side led from early on.
    pub is_early: bool,
    /// When the winning side's lead first reached [`DECISIVE_LEAD`] after `at`.
    pub decided_at: GameLoop,
    /// The team's lead at `decided_at`; negative when behind.
    pub lead: i32,
    pub cause: TurnCause,
    /// Both sides' macro from [`LOOKBACK_SECONDS`] before `at` to `decided_at`.
    pub context: MacroContext,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TurnCause {
    /// The fight most in the winning side's favour between `at` and `decided_at`.
    Fight {
        /// Into the fights passed in.
        index: usize,
        context: FightContext,
    },
    /// No fight went the winning side's way: the lead moved through economy. Income per
    /// minute averaged from a minute before `at` to `decided_at`; banked resources at
    /// `decided_at`, as a bank turns into army in one go (a Zerg remax swung 1,300 in 7 s).
    Economy {
        own_income: i32,
        enemy_income: i32,
        own_banked: i32,
        enemy_banked: i32,
    },
}

/// From the view of `team`, which won (`is_win`) or lost. `None` when the lead never got
/// decisive or ended on the losing side (e.g. a base trade, or leaving while ahead), and
/// outside 1v1s: team games' stats stop as players leave, which swung the lead by tens of
/// thousands in their last seconds.
pub fn turning_point(
    replay: &Replay,
    team: u8,
    is_win: bool,
    fights: &[Fight],
) -> Option<TurningPoint> {
    let [first, second] = &replay.players[..] else {
        return None;
    };
    let players = if first.team == team {
        (first.player_id, second.player_id)
    } else {
        (second.player_id, first.player_id)
    };
    let own = |player_id: u8| player_id == players.0;
    let lead = lead_series(&replay.stats, &own);
    // The lead as the winning side sees it: positive when the winner is ahead.
    let winner_lead = |value: i32| if is_win { value } else { -value };
    let last_behind = lead
        .iter()
        .rposition(|point| winner_lead(point.lead) <= 0)?;
    let decided = lead[last_behind..]
        .iter()
        .find(|point| winner_lead(point.lead) >= DECISIVE_LEAD)?;
    let at = lead[last_behind].at;
    let window = Period::new(
        GameLoop::from_seconds((at.as_seconds() - LOOKBACK_SECONDS).max(0.0)),
        decided.at,
    );
    let cause = match deciding_fight(fights, &own, is_win, at, decided.at) {
        Some(index) => TurnCause::Fight {
            index,
            context: fight_context(replay, &fights[index], players),
        },
        None => economy(&lead, window),
    };
    Some(TurningPoint {
        at,
        is_early: at.as_seconds() < EARLY_SECONDS,
        decided_at: decided.at,
        lead: decided.lead,
        cause,
        context: macro_context(replay, players, window, at, decided.at),
    })
}

struct LeadPoint {
    at: GameLoop,
    lead: i32,
    /// Per team, summed: income per minute and banked resources at this snapshot.
    own_income: i32,
    enemy_income: i32,
    own_banked: i32,
    enemy_banked: i32,
}

/// One point per snapshot time, own team's invested resources minus the others'.
fn lead_series(stats: &[StatsSnapshot], own: &impl Fn(u8) -> bool) -> Vec<LeadPoint> {
    let mut by_time: BTreeMap<u32, LeadPoint> = BTreeMap::new();
    for (player_id, snapshots) in by_player(stats) {
        let is_own = own(player_id);
        for (snapshot, invested) in snapshots.iter().zip(invested(&snapshots)) {
            let point = by_time.entry(snapshot.at.0).or_insert(LeadPoint {
                at: snapshot.at,
                lead: 0,
                own_income: 0,
                enemy_income: 0,
                own_banked: 0,
                enemy_banked: 0,
            });
            let income = snapshot.minerals_per_minute + snapshot.vespene_per_minute;
            let banked = snapshot.minerals + snapshot.vespene;
            if is_own {
                point.lead += invested;
                point.own_income += income;
                point.own_banked += banked;
            } else {
                point.lead -= invested;
                point.enemy_income += income;
                point.enemy_banked += banked;
            }
        }
    }
    by_time.into_values().collect()
}

/// Each player's snapshots in time order; the game repeats some at its end, and the last
/// one at a time wins.
pub(crate) fn by_player(stats: &[StatsSnapshot]) -> BTreeMap<u8, Vec<&StatsSnapshot>> {
    let mut players: BTreeMap<u8, Vec<&StatsSnapshot>> = BTreeMap::new();
    for snapshot in stats {
        let snapshots = players.entry(snapshot.player_id).or_default();
        match snapshots.last_mut() {
            Some(last) if last.at == snapshot.at => *last = snapshot,
            Some(last) if last.at > snapshot.at => {}
            _ => snapshots.push(snapshot),
        }
    }
    players
}

/// Resources spent on what is still alive, at each snapshot. Rates are per game minute and
/// snapshot times are game time, so the integral is in resources.
pub(crate) fn invested(snapshots: &[&StatsSnapshot]) -> Vec<i32> {
    let rate = |snapshot: &StatsSnapshot| {
        f64::from(snapshot.minerals_per_minute + snapshot.vespene_per_minute) / 60.0
    };
    let mut collected = 0.0;
    let mut previous: Option<&StatsSnapshot> = None;
    snapshots
        .iter()
        .map(|&snapshot| {
            if let Some(before) = previous {
                let seconds = snapshot.at.as_seconds() - before.at.as_seconds();
                collected += seconds * (rate(before) + rate(snapshot)) / 2.0;
            }
            previous = Some(snapshot);
            let banked = snapshot.minerals + snapshot.vespene;
            (collected as i32) - banked - snapshot.resources_lost
        })
        .collect()
}

/// The fight between `at` and `decided_at` that went most the winning side's way, if one did.
fn deciding_fight(
    fights: &[Fight],
    own: &impl Fn(u8) -> bool,
    is_win: bool,
    at: GameLoop,
    decided_at: GameLoop,
) -> Option<usize> {
    let from = at.as_seconds() - FIGHT_SLACK_SECONDS;
    let to = decided_at.as_seconds();
    fights
        .iter()
        .enumerate()
        .filter(|(_, fight)| fight.end.as_seconds() >= from && fight.start.as_seconds() <= to)
        .map(|(index, fight)| {
            let trade = own_trade(fight, own);
            (index, if is_win { trade } else { -trade })
        })
        .filter(|&(_, for_winner)| for_winner > 0)
        .max_by_key(|&(_, for_winner)| for_winner)
        .map(|(index, _)| index)
}

/// Resources the own team destroyed minus those it lost in the fight, workers included.
fn own_trade(fight: &Fight, own: &impl Fn(u8) -> bool) -> i32 {
    fight
        .sides
        .iter()
        .map(|side| {
            let lost = side.army_lost + WORKER_COST * side.workers_lost as i32;
            if own(side.player_id) { -lost } else { lost }
        })
        .sum()
}

fn economy(lead: &[LeadPoint], window: Period) -> TurnCause {
    let window: Vec<&LeadPoint> = lead
        .iter()
        .filter(|point| point.at >= window.start && point.at <= window.end)
        .collect();
    let average = |value: fn(&LeadPoint) -> i32| {
        let count = window.len().max(1) as i32;
        window.iter().map(|point| value(point)).sum::<i32>() / count
    };
    let decided = window.last();
    TurnCause::Economy {
        own_income: average(|point| point.own_income),
        enemy_income: average(|point| point.enemy_income),
        own_banked: decided.map_or(0, |point| point.own_banked),
        enemy_banked: decided.map_or(0, |point| point.enemy_banked),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fights::FightSide;
    use sc2_model::{GameResult, Player, Race, ToonHandle};

    /// Snapshots for both players; each point is (seconds, own income/min, enemy income/min, own lost, enemy lost).
    fn stats(points: &[(f64, i32, i32, i32, i32)]) -> Vec<StatsSnapshot> {
        let mut stats = Vec::new();
        for &(seconds, own_income, enemy_income, own_lost, enemy_lost) in points {
            for (player_id, income, lost) in
                [(1, own_income, own_lost), (2, enemy_income, enemy_lost)]
            {
                stats.push(StatsSnapshot {
                    at: GameLoop::from_seconds(seconds),
                    player_id,
                    minerals: 0,
                    vespene: 0,
                    minerals_per_minute: income,
                    vespene_per_minute: 0,
                    workers_active: 0,
                    supply_used: 0,
                    supply_cap: 0,
                    army_value: 0,
                    resources_lost: lost,
                    resources_killed: 0,
                    army_lost: lost,
                    army_killed: 0,
                });
            }
        }
        stats
    }

    fn player(player_id: u8) -> Player {
        Player {
            player_id,
            user_id: Some(u32::from(player_id)),
            name: format!("P{player_id}"),
            clan_tag: None,
            race: Race::Protoss,
            result: GameResult::Win,
            team: player_id,
            toon: "2-S2-1-1".parse::<ToonHandle>().unwrap(),
            is_human: true,
            mmr: None,
        }
    }

    fn replay(stats: Vec<StatsSnapshot>) -> Replay {
        Replay {
            map: "Test".into(),
            ended_at_unix: 0,
            game_build: 0,
            duration: GameLoop::from_seconds(900.0),
            players: vec![player(1), player(2)],
            builds: vec![],
            stats,
            units: vec![],
            commands: vec![],
            actions: vec![],
            map_record: Default::default(),
        }
    }

    fn fight(seconds: f64, own_lost: i32, enemy_lost: i32, own_workers: u32) -> Fight {
        let side = |player_id, army_lost, workers_lost| FightSide {
            player_id,
            army_before: 0,
            army_after: 0,
            army_lost,
            units_lost: vec![],
            workers_lost,
            structures_lost: 0,
            losses_to: vec![],
        };
        Fight {
            start: GameLoop::from_seconds(seconds),
            end: GameLoop::from_seconds(seconds + 10.0),
            sides: vec![side(1, own_lost, own_workers), side(2, enemy_lost, 0)],
        }
    }

    /// Even incomes, then at 400 s player 1 loses 3000 in a fight that cost player 2 500.
    fn lost_fight_at_400() -> Vec<StatsSnapshot> {
        stats(&[
            (0.0, 1000, 1000, 0, 0),
            (300.0, 1000, 1000, 0, 0),
            (390.0, 1000, 1000, 0, 0),
            (420.0, 1000, 1000, 3000, 500),
            (500.0, 1000, 1000, 3000, 500),
        ])
    }

    #[test]
    fn a_lost_game_turns_at_the_fight_that_put_it_out_of_reach() {
        let fights = [fight(200.0, 100, 900, 0), fight(400.0, 3000, 500, 0)];
        let turn = turning_point(&replay(lost_fight_at_400()), 1, false, &fights).unwrap();
        assert_eq!(turn.at, GameLoop::from_seconds(390.0));
        assert!(!turn.is_early);
        assert_eq!(turn.decided_at, GameLoop::from_seconds(420.0));
        assert_eq!(turn.lead, -2500);
        // The fight at 200 s went the loser's way: not the cause.
        assert!(matches!(turn.cause, TurnCause::Fight { index: 1, .. }));
    }

    #[test]
    fn workers_count_in_a_fights_trade() {
        // Even on army, but player 1 lost 30 workers: the fight cost them the game.
        let fights = [fight(400.0, 1000, 1000, 30)];
        let turn = turning_point(&replay(lost_fight_at_400()), 1, false, &fights).unwrap();
        assert!(matches!(turn.cause, TurnCause::Fight { index: 0, .. }));
    }

    #[test]
    fn without_a_fight_the_turn_is_economic() {
        // Player 2 out-earns player 1 from the start; the gap passes 1000 at 120 s.
        let points = [
            (0.0, 1000, 1000, 0, 0),
            (60.0, 1000, 1500, 0, 0),
            (120.0, 1000, 2000, 0, 0),
            (180.0, 1000, 2000, 0, 0),
        ];
        let turn = turning_point(&replay(stats(&points)), 1, false, &[]).unwrap();
        assert!(turn.is_early);
        let TurnCause::Economy {
            own_income,
            enemy_income,
            ..
        } = turn.cause
        else {
            panic!("expected an economic turn, got {:?}", turn.cause);
        };
        assert!(enemy_income > own_income);
    }

    #[test]
    fn a_win_turns_where_the_winner_last_trailed() {
        let fights = [fight(400.0, 3000, 500, 0)];
        // Seen from player 2, who won.
        let turn = turning_point(&replay(lost_fight_at_400()), 2, true, &fights).unwrap();
        assert_eq!(turn.lead, 2500);
        assert!(matches!(turn.cause, TurnCause::Fight { index: 0, .. }));
    }

    #[test]
    fn no_turn_when_the_lead_never_gets_decisive() {
        let points = [
            (0.0, 1000, 1000, 0, 0),
            (400.0, 1000, 1000, 400, 0),
            (500.0, 1000, 1000, 400, 0),
        ];
        assert_eq!(turning_point(&replay(stats(&points)), 1, false, &[]), None);
    }

    #[test]
    fn no_turn_when_the_loser_ended_ahead() {
        let points = [(0.0, 1000, 1000, 0, 0), (400.0, 1000, 1000, 0, 3000)];
        assert_eq!(turning_point(&replay(stats(&points)), 1, false, &[]), None);
    }
}
