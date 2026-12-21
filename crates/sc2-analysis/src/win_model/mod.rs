//! A player's chance to win at each moment of a 1v1, from a logistic model over the two
//! players' differences (see [`features`]). The app ships fitted weights ([`builtin`]) and can
//! refit them to the owner's library.

mod builtin;
mod evaluate;
mod features;
mod fit;

pub use evaluate::{
    CalibrationBin, Evaluation, PHASE_MINUTES, PhaseScores, Scores, evaluate, is_held_out,
};
pub use features::{
    FEATURE_COUNT, FEATURE_NAMES, FEATURE_VERSION, Features, GameFeatures, game_features, won,
};
pub use fit::{fit, probability};

use builtin::{BUILTIN_FEATURE_VERSION, BUILTIN_WEIGHTS};
use sc2_model::{GameLoop, Replay};

/// One moment of one game, labelled with whether the player whose view it is won.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub seconds: f64,
    pub features: Features,
    pub won: bool,
}

/// Every feature, for the full model.
pub const ALL_FEATURES: [bool; FEATURE_COUNT] = [true; FEATURE_COUNT];
/// The resources-invested lead alone, the figure "Decided" uses: the baseline a fitted model
/// has to beat.
pub const LEAD_ONLY: [bool; FEATURE_COUNT] = {
    let mut mask = [false; FEATURE_COUNT];
    mask[0] = true;
    mask
};

#[derive(Debug, Clone, PartialEq)]
pub struct WinModel {
    pub weights: Features,
}

const TEXT_VERSION_SEPARATOR: char = ':';
const TEXT_WEIGHT_SEPARATOR: char = ',';

impl WinModel {
    pub fn builtin() -> Self {
        debug_assert_eq!(BUILTIN_FEATURE_VERSION, FEATURE_VERSION);
        Self {
            weights: BUILTIN_WEIGHTS,
        }
    }

    /// "version:w1,w2,…", for keeping a fitted model in the settings.
    pub fn to_text(&self) -> String {
        let weights: Vec<String> = self.weights.iter().map(f64::to_string).collect();
        format!(
            "{FEATURE_VERSION}{TEXT_VERSION_SEPARATOR}{}",
            weights.join(&TEXT_WEIGHT_SEPARATOR.to_string())
        )
    }

    /// `None` for text that isn't a model of the current features, e.g. one fitted before the
    /// features changed: the built-in model is better than weights for other features.
    pub fn from_text(text: &str) -> Option<Self> {
        let (version, weights) = text.split_once(TEXT_VERSION_SEPARATOR)?;
        if version.parse::<u32>().ok()? != FEATURE_VERSION {
            return None;
        }
        let values: Vec<f64> = weights
            .split(TEXT_WEIGHT_SEPARATOR)
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        let weights: Features = values.try_into().ok()?;
        weights
            .iter()
            .all(|weight| weight.is_finite())
            .then_some(Self { weights })
    }

    /// `player_id`'s chance to win at each snapshot; empty outside 1v1s.
    pub fn win_chances(&self, replay: &Replay, player_id: u8) -> Vec<(GameLoop, f64)> {
        game_features(replay, player_id)
            .map(|game| {
                game.points
                    .iter()
                    .map(|(at, features)| (*at, probability(&self.weights, features)))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// A stretch where the chance moved a lot in a short time.
#[derive(Debug, Clone, PartialEq)]
pub struct Swing {
    pub from: GameLoop,
    pub to: GameLoop,
    /// The change in the chance, e.g. −0.3 for a drop from 70 % to 40 %.
    pub change: f64,
}

/// Moves of the chance within this long count as one swing: a fight and its aftermath.
const SWING_WINDOW_SECONDS: f64 = 30.0;
/// Smaller moves are ordinary back and forth.
const MIN_SWING: f64 = 0.15;
const MAX_SWINGS: usize = 5;
/// Swings starting earlier are the matchup's usual opening (a Zerg's early drones look like a
/// lead to a model that doesn't know the races), as "Decided" also finds.
const OPENING_SECONDS: f64 = 180.0;

/// The largest swings that don't overlap, at most [`MAX_SWINGS`], in time order.
pub fn swings(chances: &[(GameLoop, f64)]) -> Vec<Swing> {
    let mut candidates: Vec<Swing> = (0..chances.len())
        .filter(|&start| chances[start].0.as_seconds() >= OPENING_SECONDS)
        .filter_map(|start| largest_move_from(chances, start))
        .filter(|swing| swing.change.abs() >= MIN_SWING)
        .collect();
    candidates.sort_by(|a, b| b.change.abs().total_cmp(&a.change.abs()));
    let mut chosen: Vec<Swing> = Vec::new();
    for candidate in candidates {
        let overlaps = chosen
            .iter()
            .any(|swing| candidate.from < swing.to && swing.from < candidate.to);
        if !overlaps && chosen.len() < MAX_SWINGS {
            chosen.push(candidate);
        }
    }
    chosen.sort_by_key(|swing| swing.from);
    chosen
}

/// The largest move from `start` to a moment within [`SWING_WINDOW_SECONDS`] after it.
fn largest_move_from(chances: &[(GameLoop, f64)], start: usize) -> Option<Swing> {
    let (from, chance) = chances[start];
    chances[start + 1..]
        .iter()
        .take_while(|(at, _)| at.as_seconds() - from.as_seconds() <= SWING_WINDOW_SECONDS)
        .max_by(|(_, a), (_, b)| (a - chance).abs().total_cmp(&(b - chance).abs()))
        .map(|&(to, later)| Swing {
            from,
            to,
            change: later - chance,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: f64) -> GameLoop {
        GameLoop::from_seconds(seconds)
    }

    #[test]
    fn a_model_survives_its_text_form() {
        let mut weights = [0.0; FEATURE_COUNT];
        weights[0] = 1.25;
        weights[10] = -0.5;
        let model = WinModel { weights };
        assert_eq!(WinModel::from_text(&model.to_text()), Some(model));
    }

    #[test]
    fn text_for_other_features_is_refused() {
        let text = WinModel::builtin().to_text();
        let (_, weights) = text.split_once(':').unwrap();
        assert_eq!(
            WinModel::from_text(&format!("{}:{weights}", FEATURE_VERSION + 1)),
            None
        );
        assert_eq!(WinModel::from_text(&format!("{FEATURE_VERSION}:1,2")), None);
        assert_eq!(WinModel::from_text("garbage"), None);
    }

    #[test]
    fn the_builtin_model_is_for_the_current_features() {
        assert_eq!(BUILTIN_FEATURE_VERSION, FEATURE_VERSION);
    }

    #[test]
    fn swings_are_the_largest_moves_that_do_not_overlap() {
        let chances: Vec<(GameLoop, f64)> = [
            (0.0, 0.5),
            (7.0, 0.9),
            (190.0, 0.5),
            (197.0, 0.5),
            (204.0, 0.8),
            (211.0, 0.8),
            (300.0, 0.8),
            (307.0, 0.75),
            (400.0, 0.75),
            (407.0, 0.2),
        ]
        .into_iter()
        .map(|(seconds, chance)| (at(seconds), chance))
        .collect();
        let found: Vec<(GameLoop, f64)> = swings(&chances)
            .iter()
            .map(|swing| (swing.from, (swing.change * 100.0).round()))
            .collect();
        // The opening's jump is left out, and the small dip at 300 s is ordinary back and forth.
        assert_eq!(found, [(at(190.0), 30.0), (at(400.0), -55.0)]);
    }
}
