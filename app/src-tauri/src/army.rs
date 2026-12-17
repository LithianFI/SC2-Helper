//! The game page's Army section: army value over time and each fight's trade, seen from the
//! shown player's side (their team in team games).

use crate::detail::chart_snapshots;
use sc2_analysis::{Fight, FightSide, readable_name};
use sc2_model::{Player, Replay};
use serde::Serialize;
use std::collections::BTreeMap;

/// A fight is even when the sides' army losses differ by at most this share of the larger.
const EVEN_TRADE_MARGIN: f64 = 0.2;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmyView {
    /// Army value (resources in army units alive or in production) per stats snapshot.
    pub seconds: Vec<f64>,
    pub own_value: Vec<i32>,
    pub enemy_value: Vec<i32>,
    pub fights: Vec<FightRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FightRow {
    pub start_seconds: f64,
    pub end_seconds: f64,
    /// "won", "lost" or "even", by army resources lost.
    pub verdict: &'static str,
    pub own: FightSideRow,
    pub enemy: FightSideRow,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FightSideRow {
    pub army_before: i32,
    pub army_after: i32,
    pub army_lost: i32,
    /// Most first.
    pub units_lost: Vec<UnitsLostRow>,
    pub workers_lost: u32,
    pub structures_lost: u32,
    /// What killed this side's losses (army, workers, buildings), by killer type, most first.
    /// Kills the replay doesn't attribute are left out.
    pub killed_by: Vec<UnitsLostRow>,
    /// Each lost type by its killer, most first.
    pub losses_to: Vec<LossesToRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LossesToRow {
    pub name: String,
    /// `None` when the replay doesn't say.
    pub killer: Option<String>,
    pub count: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitsLostRow {
    /// As the game shows it.
    pub name: String,
    pub count: u32,
}

/// `fights`: the game's, as `sc2_analysis::fights` finds them.
pub fn army_view(replay: &Replay, player: &Player, fights: &[Fight]) -> ArmyView {
    let is_own = |player_id: u8| {
        replay
            .players
            .iter()
            .any(|other| other.player_id == player_id && other.team == player.team)
    };
    let mut values: BTreeMap<u32, (i32, i32)> = BTreeMap::new();
    for other in &replay.players {
        for snapshot in chart_snapshots(&replay.stats, other.player_id) {
            let (own, enemy) = values.entry(snapshot.at.0).or_default();
            *if is_own(other.player_id) { own } else { enemy } += snapshot.army_value;
        }
    }
    ArmyView {
        seconds: values
            .keys()
            .map(|&at| sc2_model::GameLoop(at).as_seconds())
            .collect(),
        own_value: values.values().map(|(own, _)| *own).collect(),
        enemy_value: values.values().map(|(_, enemy)| *enemy).collect(),
        fights: fights
            .iter()
            .map(|fight| fight_row(fight, &is_own))
            .collect(),
    }
}

fn fight_row(fight: &Fight, is_own: &impl Fn(u8) -> bool) -> FightRow {
    let (own_sides, enemy_sides): (Vec<&FightSide>, Vec<&FightSide>) =
        fight.sides.iter().partition(|side| is_own(side.player_id));
    let (own, enemy) = (side_row(&own_sides), side_row(&enemy_sides));
    FightRow {
        start_seconds: fight.start.as_seconds(),
        end_seconds: fight.end.as_seconds(),
        verdict: verdict(own.army_lost, enemy.army_lost),
        own,
        enemy,
    }
}

/// One team's sides added up.
fn side_row(sides: &[&FightSide]) -> FightSideRow {
    let mut row = FightSideRow::default();
    let mut units: BTreeMap<String, u32> = BTreeMap::new();
    let mut killers: BTreeMap<String, u32> = BTreeMap::new();
    let mut losses_to: BTreeMap<(String, Option<String>), u32> = BTreeMap::new();
    for side in sides {
        for loss in &side.losses_to {
            let killer = loss.killer.as_deref().map(readable_name);
            if let Some(killer) = &killer {
                *killers.entry(killer.clone()).or_default() += loss.count;
            }
            *losses_to
                .entry((readable_name(&loss.unit), killer))
                .or_default() += loss.count;
        }
        row.army_before += side.army_before;
        row.army_after += side.army_after;
        row.army_lost += side.army_lost;
        row.workers_lost += side.workers_lost;
        row.structures_lost += side.structures_lost;
        for lost in &side.units_lost {
            *units.entry(readable_name(&lost.unit)).or_default() += lost.count;
        }
    }
    row.units_lost = most_first(units);
    row.killed_by = most_first(killers);
    row.losses_to = losses_to
        .into_iter()
        .map(|((name, killer), count)| LossesToRow {
            name,
            killer,
            count,
        })
        .collect();
    row.losses_to
        .sort_by_key(|loss| std::cmp::Reverse(loss.count));
    row
}

fn most_first(counts: BTreeMap<String, u32>) -> Vec<UnitsLostRow> {
    let mut rows: Vec<UnitsLostRow> = counts
        .into_iter()
        .map(|(name, count)| UnitsLostRow { name, count })
        .collect();
    rows.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    rows
}

fn verdict(own_lost: i32, enemy_lost: i32) -> &'static str {
    let larger = own_lost.max(enemy_lost);
    if f64::from((own_lost - enemy_lost).abs()) <= EVEN_TRADE_MARGIN * f64::from(larger) {
        "even"
    } else if own_lost < enemy_lost {
        "won"
    } else {
        "lost"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trades_within_a_fifth_are_even() {
        assert_eq!(verdict(1000, 1200), "even");
        assert_eq!(verdict(1000, 1300), "won");
        assert_eq!(verdict(1300, 1000), "lost");
        assert_eq!(verdict(0, 0), "even");
    }

    #[test]
    fn team_sides_add_up_by_readable_name() {
        let side = |player_id, unit: &str, count| FightSide {
            player_id,
            army_before: 1000,
            army_after: 500,
            army_lost: 500,
            units_lost: vec![sc2_analysis::UnitsLost {
                unit: unit.into(),
                count,
            }],
            workers_lost: 1,
            structures_lost: 0,
            losses_to: vec![sc2_analysis::LossesTo {
                unit: unit.into(),
                killer: Some("LurkerMP".into()),
                count,
            }],
        };
        let (first, second) = (side(1, "HellionTank", 2), side(3, "Marine", 5));
        let row = side_row(&[&first, &second]);
        assert_eq!(
            (row.army_before, row.army_lost, row.workers_lost),
            (2000, 1000, 2)
        );
        let names: Vec<(&str, u32)> = row
            .units_lost
            .iter()
            .map(|lost| (lost.name.as_str(), lost.count))
            .collect();
        assert_eq!(names, vec![("Marine", 5), ("Hellbat", 2)]);
        let killers: Vec<(&str, u32)> = row
            .killed_by
            .iter()
            .map(|killer| (killer.name.as_str(), killer.count))
            .collect();
        assert_eq!(killers, vec![("Lurker", 7)]);
    }
}
