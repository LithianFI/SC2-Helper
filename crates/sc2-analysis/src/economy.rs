//! Economy over the game: how much was banked, income and spending quotient.

use sc2_model::{GameLoop, StatsSnapshot};

// Spending quotient (Do et al., used by sc2reader and others): rates spending against income,
// independent of game length. Roughly 60–80 for most ladder players, 100+ for pros.
const SQ_SCALE: f64 = 35.0;
const SQ_INCOME_FACTOR: f64 = 0.00137;
const SQ_OFFSET: f64 = 240.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Economy {
    /// Average minerals + gas banked.
    pub average_unspent: f64,
    /// Average minerals + gas collected per minute.
    pub average_income: f64,
    pub spending_quotient: f64,
}

/// The game appends extra, possibly duplicate snapshots at its end; averaging them would
/// weigh the end more, so only regular ones (strictly increasing, within the game) count.
fn regular<'a>(snapshots: &[&'a StatsSnapshot], game_end: GameLoop) -> Vec<&'a StatsSnapshot> {
    let mut kept: Vec<&StatsSnapshot> = Vec::new();
    for snapshot in snapshots.iter().filter(|snapshot| snapshot.at <= game_end) {
        if kept.last().is_none_or(|last| last.at < snapshot.at) {
            kept.push(snapshot);
        }
    }
    kept
}

/// `None` without snapshots. `snapshots` must be one player's, in time order.
pub fn economy(snapshots: &[&StatsSnapshot], game_end: GameLoop) -> Option<Economy> {
    let kept = regular(snapshots, game_end);
    if kept.is_empty() {
        return None;
    }
    let count = kept.len() as f64;
    let average_unspent = kept
        .iter()
        .map(|snapshot| f64::from(snapshot.minerals + snapshot.vespene))
        .sum::<f64>()
        / count;
    let average_income = kept
        .iter()
        .map(|snapshot| f64::from(snapshot.minerals_per_minute + snapshot.vespene_per_minute))
        .sum::<f64>()
        / count;
    // ln is undefined at 0; a bank that never rose above 1 is as good as spending gets.
    let spending_quotient =
        SQ_SCALE * (SQ_INCOME_FACTOR * average_income - average_unspent.max(1.0).ln()) + SQ_OFFSET;
    Some(Economy {
        average_unspent,
        average_income,
        spending_quotient,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(at: u32, bank: i32, income: i32, workers: i32) -> StatsSnapshot {
        StatsSnapshot {
            at: GameLoop(at),
            player_id: 1,
            minerals: bank,
            vespene: 0,
            minerals_per_minute: income,
            vespene_per_minute: 0,
            workers_active: workers,
            supply_used: 0,
            supply_cap: 0,
            army_value: 0,
            resources_lost: 0,
            resources_killed: 0,
        }
    }

    #[test]
    fn averages_ignore_duplicate_end_snapshots() {
        let stats = [
            snapshot(1, 100, 1000, 12),
            snapshot(161, 300, 2000, 20),
            snapshot(161, 9999, 9999, 99),
        ];
        let refs: Vec<&StatsSnapshot> = stats.iter().collect();
        let economy = economy(&refs, GameLoop(200)).unwrap();
        assert_eq!(economy.average_unspent, 200.0);
        assert_eq!(economy.average_income, 1500.0);
    }

    #[test]
    fn spending_quotient_matches_the_formula() {
        // I = 1500, U = 200: 35 × (0.00137 × 1500 − ln 200) + 240 ≈ 126.4
        let stats = [snapshot(1, 100, 1000, 12), snapshot(161, 300, 2000, 20)];
        let refs: Vec<&StatsSnapshot> = stats.iter().collect();
        let quotient = economy(&refs, GameLoop(200)).unwrap().spending_quotient;
        assert!((quotient - 126.48).abs() < 0.05, "{quotient}");
    }
}
