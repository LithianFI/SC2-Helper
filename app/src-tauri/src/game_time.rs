//! Which part of a game the stats cover (the whole game, early/mid/late, or chosen minutes),
//! and where the mid and late game begin. Stored as settings; the frontend applies them to
//! each game's per-minute figures (`timeRange.ts`).

use serde::{Deserialize, Serialize};

/// Longer than any real game; a larger minute is a typo.
const MAX_MINUTE: u32 = 120;
const DEFAULT_MID_FROM_MINUTE: u32 = 6;
const DEFAULT_LATE_FROM_MINUTE: u32 = 12;
const CUSTOM_PREFIX: &str = "custom:";
const RANGE_SEPARATOR: char = '-';
const PHASE_SEPARATOR: char = ',';

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum GameTime {
    Whole,
    Early,
    Mid,
    Late,
    /// Minutes `[from, to)`; `to` `None` runs to the end of the game.
    #[serde(rename_all = "camelCase")]
    Custom {
        from_minute: u32,
        to_minute: Option<u32>,
    },
}

impl GameTime {
    /// "whole", "early", "mid", "late", "custom:4-9" or "custom:4-".
    pub fn to_setting(self) -> String {
        match self {
            Self::Whole => "whole".to_owned(),
            Self::Early => "early".to_owned(),
            Self::Mid => "mid".to_owned(),
            Self::Late => "late".to_owned(),
            Self::Custom {
                from_minute,
                to_minute,
            } => {
                let to = to_minute.map_or_else(String::new, |to| to.to_string());
                format!("{CUSTOM_PREFIX}{from_minute}{RANGE_SEPARATOR}{to}")
            }
        }
    }

    /// Anything unreadable means the whole game, so a bad value never hides figures.
    pub fn from_setting(text: &str) -> Self {
        let time = match text {
            "early" => Self::Early,
            "mid" => Self::Mid,
            "late" => Self::Late,
            _ => text
                .strip_prefix(CUSTOM_PREFIX)
                .and_then(parse_custom)
                .unwrap_or(Self::Whole),
        };
        if time.is_valid() { time } else { Self::Whole }
    }

    pub fn is_valid(self) -> bool {
        match self {
            Self::Custom {
                from_minute,
                to_minute,
            } => {
                from_minute < MAX_MINUTE
                    && to_minute.is_none_or(|to| from_minute < to && to <= MAX_MINUTE)
            }
            _ => true,
        }
    }
}

fn parse_custom(range: &str) -> Option<GameTime> {
    let (from, to) = range.split_once(RANGE_SEPARATOR)?;
    let to_minute = if to.is_empty() {
        None
    } else {
        Some(to.parse().ok()?)
    };
    Some(GameTime::Custom {
        from_minute: from.parse().ok()?,
        to_minute,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamePhases {
    pub mid_from_minute: u32,
    pub late_from_minute: u32,
}

impl Default for GamePhases {
    fn default() -> Self {
        Self {
            mid_from_minute: DEFAULT_MID_FROM_MINUTE,
            late_from_minute: DEFAULT_LATE_FROM_MINUTE,
        }
    }
}

impl GamePhases {
    /// "6,12".
    pub fn to_setting(self) -> String {
        format!(
            "{}{PHASE_SEPARATOR}{}",
            self.mid_from_minute, self.late_from_minute
        )
    }

    /// Anything unreadable means the defaults.
    pub fn from_setting(text: &str) -> Self {
        text.split_once(PHASE_SEPARATOR)
            .and_then(|(mid, late)| {
                Some(Self {
                    mid_from_minute: mid.parse().ok()?,
                    late_from_minute: late.parse().ok()?,
                })
            })
            .filter(|phases| phases.is_valid())
            .unwrap_or_default()
    }

    /// The early game is at least a minute, and the late game starts after the mid game.
    pub fn is_valid(self) -> bool {
        0 < self.mid_from_minute
            && self.mid_from_minute < self.late_from_minute
            && self.late_from_minute < MAX_MINUTE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_time_round_trips_and_bad_values_mean_the_whole_game() {
        for time in [
            GameTime::Whole,
            GameTime::Early,
            GameTime::Late,
            GameTime::Custom {
                from_minute: 4,
                to_minute: Some(9),
            },
            GameTime::Custom {
                from_minute: 10,
                to_minute: None,
            },
        ] {
            assert_eq!(GameTime::from_setting(&time.to_setting()), time);
        }
        for bad in [
            "",
            "custom:",
            "custom:9-4",
            "custom:5-5",
            "custom:x-3",
            "custom:3",
            "custom:500-",
        ] {
            assert_eq!(GameTime::from_setting(bad), GameTime::Whole, "{bad:?}");
        }
    }

    #[test]
    fn phases_round_trip_and_bad_values_mean_the_defaults() {
        let phases = GamePhases {
            mid_from_minute: 5,
            late_from_minute: 14,
        };
        assert_eq!(GamePhases::from_setting(&phases.to_setting()), phases);
        for bad in ["", "6", "12,6", "0,12", "6,6", "a,b"] {
            assert_eq!(
                GamePhases::from_setting(bad),
                GamePhases::default(),
                "{bad:?}"
            );
        }
    }
}
