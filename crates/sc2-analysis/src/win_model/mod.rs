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
    BASE_COUNT, BASE_NAMES, FEATURE_VERSION, FeatureSpec, GameFeatures, Norms, RawPoint,
    game_features, won,
};
pub use fit::{fit, probability};

use builtin::BUILTIN_MODEL;
use sc2_model::{GameLoop, Race, Replay};

/// One moment of one game, labelled with whether the player whose view it is won.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub point: RawPoint,
    /// The view's race, then the opponent's.
    pub races: (Race, Race),
    pub won: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WinModel {
    pub spec: FeatureSpec,
    /// One per input of `spec`.
    pub weights: Vec<f64>,
    /// Used when `spec` measures against matchup norms; empty otherwise.
    pub norms: Norms,
}

const TEXT_VERSION_SEPARATOR: char = ':';
const TEXT_VALUE_SEPARATOR: char = ',';
const TEXT_LINE_SEPARATOR: char = '\n';

impl WinModel {
    pub fn builtin() -> Self {
        Self::from_text(BUILTIN_MODEL).expect("the built-in model is for the current features")
    }

    /// Fits `spec` to the samples, learning its matchup norms from them first if it uses any.
    pub fn fit(samples: &[Sample], spec: FeatureSpec) -> Self {
        let norms = if spec.has_matchup_norms {
            Norms::learn(samples.iter().map(|sample| (sample.races, sample.point)))
        } else {
            Norms::default()
        };
        Self {
            weights: fit(samples, spec, &norms),
            spec,
            norms,
        }
    }

    /// The chance of the sample's view winning; `inputs` is scratch space reused across calls.
    pub fn chance(&self, sample: &Sample, inputs: &mut Vec<f64>) -> f64 {
        self.spec
            .inputs(&self.norms, sample.races, &sample.point, inputs);
        probability(&self.weights, inputs)
    }

    /// For keeping a fitted model of [`FeatureSpec::CURRENT`] in the settings: a
    /// "version:w1,w2,…" line, then a "race race minute:v1,v2,…" line per matchup norm, sorted so
    /// the same model always gives the same text.
    pub fn to_text(&self) -> String {
        debug_assert_eq!(self.spec, FeatureSpec::CURRENT);
        let mut norms: Vec<String> = self
            .norms
            .entries()
            .map(|((own, other), minute, values)| {
                format!(
                    "{} {} {minute}{TEXT_VERSION_SEPARATOR}{}",
                    own.name(),
                    other.name(),
                    join_values(values)
                )
            })
            .collect();
        norms.sort();
        let header = format!(
            "{FEATURE_VERSION}{TEXT_VERSION_SEPARATOR}{}",
            join_values(&self.weights)
        );
        std::iter::once(header)
            .chain(norms)
            .collect::<Vec<_>>()
            .join(&TEXT_LINE_SEPARATOR.to_string())
    }

    /// `None` for text that isn't a model of the current inputs, e.g. one fitted before they
    /// changed: the built-in model is better than weights for other inputs.
    pub fn from_text(text: &str) -> Option<Self> {
        let mut lines = text.trim().lines();
        let (version, weights) = lines.next()?.split_once(TEXT_VERSION_SEPARATOR)?;
        if version.parse::<u32>().ok()? != FEATURE_VERSION {
            return None;
        }
        let weights = parse_values(weights)?;
        if weights.len() != FeatureSpec::CURRENT.len() {
            return None;
        }
        let norms = Norms::from_entries(lines.map(parse_norm).collect::<Option<Vec<_>>>()?)?;
        // These inputs mean little without the norms they are measured against.
        norms.entries().next()?;
        Some(Self {
            spec: FeatureSpec::CURRENT,
            weights,
            norms,
        })
    }

    /// `player_id`'s chance to win at each snapshot; empty outside 1v1s.
    pub fn win_chances(&self, replay: &Replay, player_id: u8) -> Vec<(GameLoop, f64)> {
        let Some(game) = game_features(replay, player_id) else {
            return Vec::new();
        };
        let mut inputs = Vec::new();
        game.points
            .iter()
            .map(|(at, point)| {
                self.spec
                    .inputs(&self.norms, game.races, point, &mut inputs);
                (*at, probability(&self.weights, &inputs))
            })
            .collect()
    }
}

fn join_values(values: &[f64]) -> String {
    let values: Vec<String> = values.iter().map(f64::to_string).collect();
    values.join(&TEXT_VALUE_SEPARATOR.to_string())
}

/// Finite numbers only, so a damaged setting can't make every chance NaN.
fn parse_values(text: &str) -> Option<Vec<f64>> {
    let values: Vec<f64> = text
        .split(TEXT_VALUE_SEPARATOR)
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    values
        .iter()
        .all(|value| value.is_finite())
        .then_some(values)
}

fn parse_norm(line: &str) -> Option<((Race, Race), usize, [f64; BASE_COUNT])> {
    let (key, values) = line.split_once(TEXT_VERSION_SEPARATOR)?;
    let mut parts = key.split(' ');
    let mut race = || match Race::from_replay_name(parts.next()?) {
        Race::Unknown => None,
        known => Some(known),
    };
    let races = (race()?, race()?);
    let minute = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let values = parse_values(values)?.try_into().ok()?;
    Some((races, minute, values))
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
/// Swings starting earlier are noise: while totals are small the chance moves 15 points within
/// 30 s in most games of every matchup, mirrors included, even measured against matchup norms.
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

    fn norm_moment(races: (Race, Race), seconds: f32, lead: f32) -> ((Race, Race), RawPoint) {
        let mut base = [0.0; BASE_COUNT];
        base[0] = lead;
        let point = RawPoint {
            seconds,
            base,
            supply_total: 100.0,
        };
        (races, point)
    }

    fn sample_model() -> WinModel {
        let mut weights = vec![0.0; FeatureSpec::CURRENT.len()];
        weights[0] = 1.25;
        weights[10] = -0.5;
        let norms = Norms::learn([
            norm_moment((Race::Protoss, Race::Zerg), 90.0, -1.5),
            norm_moment((Race::Terran, Race::Terran), 400.0, 0.1),
        ]);
        WinModel {
            spec: FeatureSpec::CURRENT,
            weights,
            norms,
        }
    }

    #[test]
    fn a_model_survives_its_text_form() {
        let model = sample_model();
        let text = model.to_text();
        assert_eq!(WinModel::from_text(&text), Some(model.clone()));
        assert_eq!(text, model.to_text(), "the text is the same every time");
    }

    #[test]
    fn text_for_other_features_is_refused() {
        let text = sample_model().to_text();
        let (_, rest) = text.split_once(':').unwrap();
        let other_version = format!("{}:{rest}", FEATURE_VERSION + 1);
        assert_eq!(WinModel::from_text(&other_version), None);
        let first_version = "1:0.47,-0.05,5.7,-0.28,1.56,-0.15,0.3,0.34,0.34,0.32,0.05";
        assert_eq!(WinModel::from_text(first_version), None);
        let (weights, _) = text.split_once('\n').unwrap();
        assert_eq!(WinModel::from_text(weights), None, "norms are missing");
        assert_eq!(WinModel::from_text(&format!("{FEATURE_VERSION}:1,2")), None);
        assert_eq!(WinModel::from_text(&text.replace("Zerg", "Zorg")), None);
        assert_eq!(WinModel::from_text(&text.replacen("1.25", "NaN", 1)), None);
        assert_eq!(WinModel::from_text("garbage"), None);
    }

    #[test]
    fn the_builtin_model_is_for_the_current_features() {
        let model = WinModel::builtin();
        assert_eq!(model.spec, FeatureSpec::CURRENT);
        assert_eq!(WinModel::from_text(&model.to_text()), Some(model));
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
