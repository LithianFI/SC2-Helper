//! Decides when to announce build steps: each step once, `lead_seconds` before it is due.

use crate::BuildOrderStep;

/// A cue whose moment passed longer ago than this is skipped rather than spoken late, so
/// opening the app (or switching builds) mid-game does not read out a backlog.
const STALE_CUE_SECONDS: f64 = 3.0;

#[derive(Debug, Default, Clone)]
pub struct CueTracker {
    /// Steps before this index have been announced or skipped.
    next: usize,
    last_clock: Option<f64>,
}

impl CueTracker {
    /// Indexes of the steps to announce now. A clock that goes backwards (a new game,
    /// or a replay rewound) starts over.
    pub fn due(&mut self, steps: &[BuildOrderStep], clock: f64, lead_seconds: f64) -> Vec<usize> {
        if self.last_clock.is_some_and(|last| clock < last) {
            self.next = 0;
        }
        self.last_clock = Some(clock);
        let mut due = Vec::new();
        while let Some(step) = steps.get(self.next) {
            let cue_at = step.at_seconds - lead_seconds;
            if cue_at > clock {
                break;
            }
            if clock - cue_at <= STALE_CUE_SECONDS {
                due.push(self.next);
            }
            self.next += 1;
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAD: f64 = 5.0;

    fn steps(times: &[f64]) -> Vec<BuildOrderStep> {
        times
            .iter()
            .map(|&at_seconds| BuildOrderStep {
                at_seconds,
                text: format!("at {at_seconds}"),
                say: None,
                unit: String::new(),
                count: 1,
            })
            .collect()
    }

    #[test]
    fn announces_each_step_once_ahead_of_time() {
        let build = steps(&[20.0, 40.0]);
        let mut tracker = CueTracker::default();
        assert!(tracker.due(&build, 14.0, LEAD).is_empty());
        assert_eq!(tracker.due(&build, 15.0, LEAD), vec![0]);
        assert!(tracker.due(&build, 16.0, LEAD).is_empty());
        assert_eq!(tracker.due(&build, 35.5, LEAD), vec![1]);
    }

    #[test]
    fn steps_at_the_same_time_come_together() {
        let build = steps(&[20.0, 20.0, 30.0]);
        let mut tracker = CueTracker::default();
        assert_eq!(tracker.due(&build, 15.0, LEAD), vec![0, 1]);
    }

    #[test]
    fn joining_mid_game_skips_the_backlog() {
        let build = steps(&[20.0, 40.0, 60.0, 80.0]);
        let mut tracker = CueTracker::default();
        // 40 s step's cue was at 35 s, 2 s ago: still worth saying. The 20 s one is stale.
        assert_eq!(tracker.due(&build, 37.0, LEAD), vec![1]);
        assert_eq!(tracker.due(&build, 55.0, LEAD), vec![2]);
    }

    #[test]
    fn paused_clock_announces_nothing_new() {
        let build = steps(&[20.0]);
        let mut tracker = CueTracker::default();
        assert_eq!(tracker.due(&build, 15.0, LEAD), vec![0]);
        assert!(tracker.due(&build, 15.0, LEAD).is_empty());
    }

    #[test]
    fn clock_going_back_starts_over() {
        let build = steps(&[20.0]);
        let mut tracker = CueTracker::default();
        assert_eq!(tracker.due(&build, 15.0, LEAD), vec![0]);
        assert!(tracker.due(&build, 1.0, LEAD).is_empty());
        assert_eq!(tracker.due(&build, 15.0, LEAD), vec![0]);
    }
}
