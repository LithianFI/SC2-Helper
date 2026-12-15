//! Half-open time ranges `[start, end)` and set operations on sorted, merged lists of them.

use sc2_model::GameLoop;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub start: GameLoop,
    pub end: GameLoop,
}

impl Period {
    pub fn new(start: GameLoop, end: GameLoop) -> Self {
        Self { start, end }
    }

    pub fn seconds(self) -> f64 {
        self.end.as_seconds() - self.start.as_seconds()
    }

    fn is_empty(self) -> bool {
        self.end <= self.start
    }
}

#[cfg(test)]
pub fn total_seconds(periods: &[Period]) -> f64 {
    // `sum()` of no floats is -0.0, which displays as "-0".
    periods
        .iter()
        .fold(0.0, |total, period| total + period.seconds())
}

/// Sorts and joins overlapping or touching periods; drops empty ones.
pub fn merge(mut periods: Vec<Period>) -> Vec<Period> {
    periods.retain(|period| !period.is_empty());
    periods.sort_by_key(|period| period.start);
    let mut merged: Vec<Period> = Vec::with_capacity(periods.len());
    for period in periods {
        match merged.last_mut() {
            Some(last) if period.start <= last.end => last.end = last.end.max(period.end),
            _ => merged.push(period),
        }
    }
    merged
}

/// The parts of `base` not covered by `remove`. Both must be merged.
pub fn subtract(base: &[Period], remove: &[Period]) -> Vec<Period> {
    let mut result = Vec::new();
    for &period in base {
        let mut cursor = period.start;
        for cut in remove
            .iter()
            .filter(|cut| cut.end > period.start && cut.start < period.end)
        {
            if cut.start > cursor {
                result.push(Period::new(cursor, cut.start));
            }
            cursor = cursor.max(cut.end);
        }
        if cursor < period.end {
            result.push(Period::new(cursor, period.end));
        }
    }
    result
}

/// The parts covered by both. Both must be merged.
pub fn intersect(left: &[Period], right: &[Period]) -> Vec<Period> {
    let mut result = Vec::new();
    for &a in left {
        for &b in right {
            let overlap = Period::new(a.start.max(b.start), a.end.min(b.end));
            if !overlap.is_empty() {
                result.push(overlap);
            }
        }
    }
    result
}

pub const SECONDS_PER_MINUTE: f64 = 60.0;

/// How many minute buckets a game of this length has: the last one may be partial.
pub fn minute_count(game_end: GameLoop) -> usize {
    (game_end.as_seconds() / SECONDS_PER_MINUTE).ceil() as usize
}

/// The minute bucket a moment falls in, clamped to the last of `minutes`.
pub fn minute_of(at: GameLoop, minutes: usize) -> usize {
    ((at.as_seconds() / SECONDS_PER_MINUTE) as usize).min(minutes.saturating_sub(1))
}

/// Seconds of `periods` falling in each of `minutes` game minutes. Overlapping periods
/// (e.g. one per building) each count, as their totals do.
pub fn seconds_by_minute(periods: &[Period], minutes: usize) -> Vec<f64> {
    let mut buckets = vec![0.0; minutes];
    for period in periods {
        let (start, end) = (period.start.as_seconds(), period.end.as_seconds());
        let first = (start / SECONDS_PER_MINUTE) as usize;
        for (minute, bucket) in buckets.iter_mut().enumerate().skip(first) {
            let from = start.max(minute as f64 * SECONDS_PER_MINUTE);
            let to = end.min((minute + 1) as f64 * SECONDS_PER_MINUTE);
            if to <= from {
                break;
            }
            *bucket += to - from;
        }
    }
    buckets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(start: u32, end: u32) -> Period {
        Period::new(GameLoop(start), GameLoop(end))
    }

    #[test]
    fn merges_overlapping_and_touching() {
        assert_eq!(
            merge(vec![p(10, 20), p(0, 5), p(5, 8), p(15, 30), p(40, 40)]),
            vec![p(0, 8), p(10, 30)]
        );
    }

    #[test]
    fn subtracts_holes() {
        assert_eq!(
            subtract(&[p(0, 100)], &[p(10, 20), p(50, 120)]),
            vec![p(0, 10), p(20, 50)]
        );
        assert_eq!(subtract(&[p(0, 10)], &[]), vec![p(0, 10)]);
    }

    #[test]
    fn splits_seconds_across_minutes() {
        let at = |seconds: f64| GameLoop::from_seconds(seconds);
        let periods = [
            Period::new(at(50.0), at(130.0)),
            Period::new(at(10.0), at(20.0)),
        ];
        let buckets = seconds_by_minute(&periods, 3);
        let expected = [20.0, 60.0, 10.0];
        for (bucket, want) in buckets.iter().zip(expected) {
            assert!((bucket - want).abs() < 0.1, "{buckets:?}");
        }
    }

    #[test]
    fn counts_partial_last_minutes() {
        assert_eq!(minute_count(GameLoop::from_seconds(121.0)), 3);
        assert_eq!(minute_of(GameLoop::from_seconds(500.0), 3), 2);
    }

    #[test]
    fn intersects() {
        assert_eq!(
            intersect(&[p(0, 10), p(20, 30)], &[p(5, 25)]),
            vec![p(5, 10), p(20, 25)]
        );
    }
}
