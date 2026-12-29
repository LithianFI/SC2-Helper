//! OBS recordings of live games, matched to a game's replay by end time and length, as live
//! builds are: the replay is imported on its own, possibly before the recording is saved.

use crate::planned_builds::{MAX_END_GAP_SECONDS, MAX_LENGTH_GAP_SECONDS};
use crate::{Store, StoreResult};
use rusqlite::{OptionalExtension, params};

#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// The video file, as OBS named it.
    pub path: String,
    pub started_at_unix: i64,
    /// Wall-clock time live mode saw the game end.
    pub ended_at_unix: i64,
    /// The game clock then.
    pub duration_seconds: f64,
}

impl Store {
    pub fn record_recording(&self, recording: &Recording) -> StoreResult<()> {
        self.connection.execute(
            "INSERT INTO recordings (path, started_at_unix, ended_at_unix, duration_seconds)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                recording.path,
                recording.started_at_unix,
                recording.ended_at_unix,
                recording.duration_seconds
            ],
        )?;
        Ok(())
    }

    /// The recording of the game that ended then and lasted that long, the closest in time.
    pub fn recording_near(
        &self,
        ended_at_unix: i64,
        duration_seconds: f64,
    ) -> StoreResult<Option<String>> {
        self.connection
            .query_row(
                "SELECT path FROM recordings
                 WHERE ended_at_unix BETWEEN ?1 - ?3 AND ?1 + ?3
                   AND abs(duration_seconds - ?2) <= ?4
                 ORDER BY abs(ended_at_unix - ?1)
                 LIMIT 1",
                params![
                    ended_at_unix,
                    duration_seconds,
                    MAX_END_GAP_SECONDS,
                    MAX_LENGTH_GAP_SECONDS
                ],
                |row| row.get(0),
            )
            .optional()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recording(path: &str, ended_at_unix: i64, duration_seconds: f64) -> Recording {
        Recording {
            path: path.to_owned(),
            started_at_unix: ended_at_unix - duration_seconds as i64,
            ended_at_unix,
            duration_seconds,
        }
    }

    #[test]
    fn matches_the_game_by_end_and_length() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.recording_near(1000, 600.0).unwrap(), None);
        for row in [
            recording("too-long.mkv", 990, 640.0),
            recording("earlier-game.mkv", 300, 600.0),
            recording("further-off.mkv", 950, 597.0),
            recording("this-game.mkv", 980, 597.0),
        ] {
            store.record_recording(&row).unwrap();
        }
        assert_eq!(
            store.recording_near(1000, 600.0).unwrap().as_deref(),
            Some("this-game.mkv")
        );
        assert_eq!(store.recording_near(5000, 600.0).unwrap(), None);
    }
}
