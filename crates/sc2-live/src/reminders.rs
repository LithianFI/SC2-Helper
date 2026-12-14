//! Timed reminders spoken during a game ("Scout" at 3:30, "Check upgrades" every 60 s), from a
//! build file's `[[reminders]]` and from the general `reminders.toml` that applies to every game.

use crate::builds::{BuildError, format_clock, parse_clock};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Repeats stop here even without `until`: longer games are rare and the list stays small.
pub const REMINDER_HORIZON_SECONDS: f64 = 60.0 * 60.0;
/// Shorter repeats would talk over everything else.
pub const MIN_EVERY_SECONDS: u32 = 10;
const GENERAL_FILE: &str = "reminders.toml";
const TEMPORARY_EXTENSION: &str = "toml-saving";
const GENERAL_HEADER: &str = "# Reminders spoken in every game, whatever the build. Written by SC2 Helper; \
                              edit it as you like.\n# time = first time (m:ss); every = repeat every N \
                              seconds (optional); until = last time (m:ss, optional); say = spoken instead \
                              of text (optional).\n\n";

#[derive(Debug, Clone, PartialEq)]
pub struct Reminder {
    /// The first time it is due, on the game clock.
    pub at_seconds: f64,
    pub every_seconds: Option<u32>,
    /// No repeat after this; `None` repeats to [`REMINDER_HORIZON_SECONDS`].
    pub until_seconds: Option<f64>,
    pub text: String,
    /// What to speak instead of `text`, if set.
    pub say: Option<String>,
}

impl Reminder {
    /// Every time it is due, in order.
    pub fn times(&self) -> impl Iterator<Item = f64> + '_ {
        let last = self
            .until_seconds
            .unwrap_or(REMINDER_HORIZON_SECONDS)
            .min(REMINDER_HORIZON_SECONDS);
        let step = self.every_seconds.map(f64::from);
        std::iter::successors(Some(self.at_seconds), move |&time| {
            step.map(|step| time + step)
        })
        .take_while(move |&time| time <= last)
    }

    pub fn spoken(&self) -> &str {
        self.say.as_deref().unwrap_or(&self.text)
    }

    /// Why it can't be used, if it can't.
    pub fn problem(&self) -> Option<String> {
        if self.text.trim().is_empty() {
            return Some("the text is empty".to_owned());
        }
        if self
            .every_seconds
            .is_some_and(|every| every < MIN_EVERY_SECONDS)
        {
            return Some(format!(
                "repeats must be at least {MIN_EVERY_SECONDS} s apart"
            ));
        }
        if self
            .until_seconds
            .is_some_and(|until| until < self.at_seconds)
        {
            return Some("\"until\" is before the first time".to_owned());
        }
        None
    }
}

/// Each time any reminder is due, as (time, index into `reminders`), sorted by time.
pub fn reminder_schedule(reminders: &[Reminder]) -> Vec<(f64, usize)> {
    let mut schedule: Vec<(f64, usize)> = reminders
        .iter()
        .enumerate()
        .flat_map(|(index, reminder)| reminder.times().map(move |time| (time, index)))
        .collect();
    schedule.sort_by(|a, b| a.0.total_cmp(&b.0));
    schedule
}

/// A reminder as written in a file.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReminderFile {
    time: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    every: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    until: Option<String>,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    say: Option<String>,
}

pub(crate) fn from_files(files: Vec<ReminderFile>) -> Result<Vec<Reminder>, BuildError> {
    files
        .into_iter()
        .enumerate()
        .map(|(index, file)| {
            let number = index + 1;
            let bad_time = |time: &str| BuildError::BadReminder {
                reminder: number,
                problem: format!("time {time:?} is not m:ss"),
            };
            let at_seconds = parse_clock(&file.time).ok_or_else(|| bad_time(&file.time))?;
            let until_seconds = match &file.until {
                Some(until) => Some(parse_clock(until).ok_or_else(|| bad_time(until))?),
                None => None,
            };
            let reminder = Reminder {
                at_seconds,
                every_seconds: file.every,
                until_seconds,
                text: file.text,
                say: file.say,
            };
            match reminder.problem() {
                Some(problem) => Err(BuildError::BadReminder {
                    reminder: number,
                    problem,
                }),
                None => Ok(reminder),
            }
        })
        .collect()
}

pub(crate) fn to_files(reminders: &[Reminder]) -> Vec<ReminderFile> {
    reminders
        .iter()
        .map(|reminder| ReminderFile {
            time: format_clock(reminder.at_seconds),
            every: reminder.every_seconds,
            until: reminder.until_seconds.map(format_clock),
            text: reminder.text.clone(),
            say: reminder.say.clone(),
        })
        .collect()
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct GeneralFile {
    #[serde(default)]
    reminders: Vec<ReminderFile>,
}

/// The reminders for every game, from `<dir>/reminders.toml`; none if the file doesn't exist.
pub fn load_general_reminders(dir: &Path) -> Result<Vec<Reminder>, BuildError> {
    let text = match std::fs::read_to_string(dir.join(GENERAL_FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(BuildError::Io(error)),
    };
    let file: GeneralFile = toml::from_str(&text).map_err(BuildError::Toml)?;
    from_files(file.reminders)
}

/// Replaces `<dir>/reminders.toml`, through a temporary file so a reader never sees half of it.
pub fn save_general_reminders(dir: &Path, reminders: &[Reminder]) -> Result<(), BuildError> {
    if let Some((index, problem)) = reminders
        .iter()
        .enumerate()
        .find_map(|(index, reminder)| reminder.problem().map(|problem| (index, problem)))
    {
        return Err(BuildError::BadReminder {
            reminder: index + 1,
            problem,
        });
    }
    let file = GeneralFile {
        reminders: to_files(reminders),
    };
    let body = toml::to_string(&file).map_err(BuildError::Write)?;
    std::fs::create_dir_all(dir).map_err(BuildError::Io)?;
    let path = dir.join(GENERAL_FILE);
    let temporary = path.with_extension(TEMPORARY_EXTENSION);
    std::fs::write(&temporary, format!("{GENERAL_HEADER}{body}"))
        .and_then(|()| std::fs::rename(&temporary, &path))
        .map_err(BuildError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reminder(at: f64, every: Option<u32>, until: Option<f64>) -> Reminder {
        Reminder {
            at_seconds: at,
            every_seconds: every,
            until_seconds: until,
            text: "x".to_owned(),
            say: None,
        }
    }

    #[test]
    fn one_off_is_due_once() {
        assert_eq!(
            reminder(210.0, None, None).times().collect::<Vec<_>>(),
            vec![210.0]
        );
    }

    #[test]
    fn repeats_until_the_last_time_inclusive() {
        let times: Vec<f64> = reminder(60.0, Some(30), Some(120.0)).times().collect();
        assert_eq!(times, vec![60.0, 90.0, 120.0]);
    }

    #[test]
    fn open_repeat_stops_at_the_horizon() {
        let count = reminder(0.0, Some(60), None).times().count();
        assert_eq!(count, 61);
    }

    #[test]
    fn schedule_merges_reminders_by_time() {
        let schedule = reminder_schedule(&[
            reminder(100.0, None, None),
            reminder(40.0, Some(40), Some(120.0)),
        ]);
        assert_eq!(schedule, vec![(40.0, 1), (80.0, 1), (100.0, 0), (120.0, 1)]);
    }

    #[test]
    fn problems_are_reported() {
        assert!(reminder(0.0, Some(5), None).problem().is_some());
        assert!(reminder(100.0, Some(30), Some(50.0)).problem().is_some());
        let mut empty = reminder(0.0, None, None);
        empty.text = " ".to_owned();
        assert!(empty.problem().is_some());
        assert!(reminder(0.0, Some(30), Some(60.0)).problem().is_none());
    }

    #[test]
    fn general_file_round_trips_and_missing_means_none() {
        let dir = std::env::temp_dir().join(format!("sc2-live-reminders-{}", std::process::id()));
        let missing = load_general_reminders(&dir).unwrap();
        let mut saved = vec![
            reminder(60.0, Some(45), Some(360.0)),
            reminder(210.0, None, None),
        ];
        saved[1].say = Some("Go scout".to_owned());
        save_general_reminders(&dir, &saved).unwrap();
        let loaded = load_general_reminders(&dir).unwrap();
        let refused = save_general_reminders(&dir, &[reminder(0.0, Some(1), None)]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(missing.is_empty());
        assert_eq!(loaded, saved);
        assert!(matches!(
            refused,
            Err(BuildError::BadReminder { reminder: 1, .. })
        ));
    }
}
