//! How well weights predict games they were not fitted to: overall, by game phase, and whether
//! "70 %" moments are won about 70 % of the time.

use super::{Sample, WinModel};

/// Phase starts in game minutes; the last phase runs to the end.
pub const PHASE_MINUTES: [u32; 4] = [0, 5, 10, 15];
/// Calibration groups by the favourite's chance, from 50 % in steps of this.
const CALIBRATION_STEP_PERCENT: u32 = 10;
const PERCENT: f64 = 100.0;
const SECONDS_PER_MINUTE: f64 = 60.0;
/// Keeps the log loss finite for a sure prediction that went wrong.
const MIN_PROBABILITY: f64 = 1e-12;
/// One game in this many is held out for testing.
const HELD_OUT_EVERY: u64 = 5;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scores {
    pub samples: usize,
    /// Mean negative log likelihood; 0.693 is a coin flip, lower is better.
    pub log_loss: f64,
    /// Mean squared error of the chance; 0.25 is a coin flip, lower is better.
    pub brier: f64,
    /// Share of moments where the favourite went on to win.
    pub accuracy: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhaseScores {
    pub from_minutes: u32,
    pub scores: Scores,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationBin {
    /// The favourite's chance from here to the next step, e.g. 70 for 70–80 %.
    pub from_percent: u32,
    pub samples: usize,
    /// The favourite's mean predicted chance.
    pub predicted: f64,
    /// How often the favourite won.
    pub actual: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Evaluation {
    pub overall: Scores,
    pub phases: Vec<PhaseScores>,
    pub calibration: Vec<CalibrationBin>,
}

pub fn evaluate(model: &WinModel, samples: &[Sample]) -> Evaluation {
    let mut inputs = Vec::new();
    let predictions: Vec<(f64, &Sample)> = samples
        .iter()
        .map(|sample| (model.chance(sample, &mut inputs), sample))
        .collect();
    let phases = PHASE_MINUTES
        .iter()
        .enumerate()
        .map(|(index, &from)| {
            let to = PHASE_MINUTES
                .get(index + 1)
                .map_or(f64::INFINITY, |&to| f64::from(to));
            let in_phase: Vec<(f64, &Sample)> = predictions
                .iter()
                .filter(|(_, sample)| {
                    let minutes = f64::from(sample.point.seconds) / SECONDS_PER_MINUTE;
                    minutes >= f64::from(from) && minutes < to
                })
                .copied()
                .collect();
            PhaseScores {
                from_minutes: from,
                scores: scores(&in_phase),
            }
        })
        .collect();
    Evaluation {
        overall: scores(&predictions),
        phases,
        calibration: calibration(&predictions),
    }
}

/// Whether the game with this key is held out for testing. A hash rather than a random draw, so
/// a game stays on the same side across recalibrations and models compare on the same games.
pub fn is_held_out(game_key: &str) -> bool {
    fnv1a(game_key.as_bytes()).is_multiple_of(HELD_OUT_EVERY)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    bytes.iter().fold(OFFSET, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(PRIME)
    })
}

fn scores(predictions: &[(f64, &Sample)]) -> Scores {
    if predictions.is_empty() {
        return Scores::default();
    }
    let count = predictions.len() as f64;
    let mut log_loss = 0.0;
    let mut brier = 0.0;
    let mut correct = 0usize;
    for (p, sample) in predictions {
        let outcome = f64::from(u8::from(sample.won));
        let p_actual = if sample.won { *p } else { 1.0 - p };
        log_loss -= p_actual.max(MIN_PROBABILITY).ln();
        brier += (p - outcome).powi(2);
        correct += usize::from((*p > 0.5) == sample.won && *p != 0.5);
    }
    Scores {
        samples: predictions.len(),
        log_loss: log_loss / count,
        brier: brier / count,
        accuracy: correct as f64 / count,
    }
}

/// The favourite's chance against how often it won, from 50 % up; even moments (exactly 50 %)
/// have no favourite and are left out.
fn calibration(predictions: &[(f64, &Sample)]) -> Vec<CalibrationBin> {
    let steps = (50 / CALIBRATION_STEP_PERCENT) as usize;
    let mut bins: Vec<(usize, f64, usize)> = vec![(0, 0.0, 0); steps];
    for (p, sample) in predictions {
        if *p == 0.5 {
            continue;
        }
        let (favourite, favourite_won) = if *p > 0.5 {
            (*p, sample.won)
        } else {
            (1.0 - p, !sample.won)
        };
        let step = f64::from(CALIBRATION_STEP_PERCENT) / PERCENT;
        let index = (((favourite - 0.5) / step) as usize).min(steps - 1);
        let bin = &mut bins[index];
        bin.0 += 1;
        bin.1 += favourite;
        bin.2 += usize::from(favourite_won);
    }
    bins.into_iter()
        .enumerate()
        .filter(|(_, (count, _, _))| *count > 0)
        .map(|(index, (count, predicted, wins))| CalibrationBin {
            from_percent: 50 + index as u32 * CALIBRATION_STEP_PERCENT,
            samples: count,
            predicted: predicted / count as f64,
            actual: wins as f64 / count as f64,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win_model::features::{BASE_COUNT, FeatureSpec, Norms, RawPoint};
    use sc2_model::Race;

    fn sample(lead: f32, seconds: f32, won: bool) -> Sample {
        let mut base = [0.0; BASE_COUNT];
        base[0] = lead;
        Sample {
            point: RawPoint {
                seconds,
                base,
                supply_total: 0.0,
            },
            races: (Race::Protoss, Race::Zerg),
            won,
        }
    }

    fn lead_model(weight: f64) -> WinModel {
        WinModel {
            spec: FeatureSpec::LEAD_ONLY,
            weights: vec![weight],
            norms: Norms::default(),
        }
    }

    #[test]
    fn a_coin_flip_scores_as_one() {
        let samples = [sample(1.0, 60.0, true), sample(-1.0, 60.0, true)];
        let evaluation = evaluate(&lead_model(0.0), &samples);
        assert!((evaluation.overall.log_loss - 2.0_f64.ln()).abs() < 1e-12);
        assert!((evaluation.overall.brier - 0.25).abs() < 1e-12);
        assert_eq!(evaluation.overall.accuracy, 0.0);
        assert!(evaluation.calibration.is_empty());
    }

    #[test]
    fn moments_fall_into_their_phase_and_calibration_group() {
        // ln 3 makes a lead of 1 a 75 % favourite.
        let model = lead_model(3.0_f64.ln());
        let samples = [
            sample(1.0, 30.0, true),
            sample(1.0, 400.0, false),
            sample(-1.0, 700.0, false),
        ];
        let evaluation = evaluate(&model, &samples);
        let counts: Vec<usize> = evaluation
            .phases
            .iter()
            .map(|phase| phase.scores.samples)
            .collect();
        assert_eq!(counts, [1, 1, 1, 0]);
        let bin = &evaluation.calibration[0];
        assert_eq!((bin.from_percent, bin.samples), (70, 3));
        assert!((bin.predicted - 0.75).abs() < 1e-12);
        assert!((bin.actual - 2.0 / 3.0).abs() < 1e-12);
    }

    #[test]
    fn about_one_game_in_five_is_held_out() {
        let held_out = (0..1000)
            .filter(|index| is_held_out(&format!("game {index}")))
            .count();
        assert!((150..250).contains(&held_out), "{held_out}");
    }
}
