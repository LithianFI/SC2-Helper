//! Decides when to announce cues (build steps, reminders): each once, `lead_seconds` before it is due.

/// A cue whose moment passed longer ago than this is skipped rather than spoken late, so
/// opening the app (or switching builds) mid-game does not read out a backlog.
const STALE_CUE_SECONDS: f64 = 3.0;
/// Steps this close after another are spoken with it: "Gate and Gas", not two cues in a row.
pub const CUE_MERGE_SECONDS: f64 = 4.0;

#[derive(Debug, Default, Clone)]
pub struct CueTracker {
    /// Cues before this index have been announced or skipped.
    next: usize,
    last_clock: Option<f64>,
}

impl CueTracker {
    /// Indexes of the cues to announce now; `times` are when each is due, sorted. Cues due
    /// within `merge_seconds` after the first one come with it, as one phrase rather than a
    /// queue of sentences. A clock that goes backwards (a new game, or a replay rewound)
    /// starts over.
    pub fn due(
        &mut self,
        times: &[f64],
        clock: f64,
        lead_seconds: f64,
        merge_seconds: f64,
    ) -> Vec<usize> {
        if self.last_clock.is_some_and(|last| clock < last) {
            self.next = 0;
        }
        self.last_clock = Some(clock);
        let mut due = Vec::new();
        let mut merge_until: Option<f64> = None;
        while let Some(&time) = times.get(self.next) {
            let is_merged = merge_until.is_some_and(|until| time <= until);
            let cue_at = time - lead_seconds;
            if !is_merged && cue_at > clock {
                break;
            }
            if is_merged || clock - cue_at <= STALE_CUE_SECONDS {
                merge_until.get_or_insert(time + merge_seconds);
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

    fn steps(times: &[f64]) -> Vec<f64> {
        times.to_vec()
    }

    #[test]
    fn announces_each_step_once_ahead_of_time() {
        let build = steps(&[20.0, 40.0]);
        let mut tracker = CueTracker::default();
        assert!(tracker.due(&build, 14.0, LEAD, 0.0).is_empty());
        assert_eq!(tracker.due(&build, 15.0, LEAD, 0.0), vec![0]);
        assert!(tracker.due(&build, 16.0, LEAD, 0.0).is_empty());
        assert_eq!(tracker.due(&build, 35.5, LEAD, 0.0), vec![1]);
    }

    #[test]
    fn steps_at_the_same_time_come_together() {
        let build = steps(&[20.0, 20.0, 30.0]);
        let mut tracker = CueTracker::default();
        assert_eq!(tracker.due(&build, 15.0, LEAD, 0.0), vec![0, 1]);
    }

    #[test]
    fn joining_mid_game_skips_the_backlog() {
        let build = steps(&[20.0, 40.0, 60.0, 80.0]);
        let mut tracker = CueTracker::default();
        // 40 s step's cue was at 35 s, 2 s ago: still worth saying. The 20 s one is stale.
        assert_eq!(tracker.due(&build, 37.0, LEAD, 0.0), vec![1]);
        assert_eq!(tracker.due(&build, 55.0, LEAD, 0.0), vec![2]);
    }

    #[test]
    fn paused_clock_announces_nothing_new() {
        let build = steps(&[20.0]);
        let mut tracker = CueTracker::default();
        assert_eq!(tracker.due(&build, 15.0, LEAD, 0.0), vec![0]);
        assert!(tracker.due(&build, 15.0, LEAD, 0.0).is_empty());
    }

    #[test]
    fn clock_going_back_starts_over() {
        let build = steps(&[20.0]);
        let mut tracker = CueTracker::default();
        assert_eq!(tracker.due(&build, 15.0, LEAD, 0.0), vec![0]);
        assert!(tracker.due(&build, 1.0, LEAD, 0.0).is_empty());
        assert_eq!(tracker.due(&build, 15.0, LEAD, 0.0), vec![0]);
    }

    #[test]
    fn steps_close_after_the_first_are_merged_into_its_cue() {
        let build = steps(&[20.0, 23.0, 24.0, 26.0]);
        let mut tracker = CueTracker::default();
        // The window runs from the first step, not chained: 26 s gets its own cue.
        assert_eq!(tracker.due(&build, 15.0, LEAD, 4.0), vec![0, 1, 2]);
        assert!(tracker.due(&build, 19.0, LEAD, 4.0).is_empty());
        assert_eq!(tracker.due(&build, 21.0, LEAD, 4.0), vec![3]);
    }
}
