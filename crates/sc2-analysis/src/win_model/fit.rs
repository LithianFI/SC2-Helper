//! Logistic regression without an intercept, fitted by Newton's method with a small L2 penalty.
//! A dozen features and some hundred thousand samples converge in a handful of steps, so no
//! library is needed.

use super::Sample;
use super::features::{FEATURE_COUNT, Features};

/// Keeps weights finite when a feature separates the samples perfectly (tiny test sets), and
/// barely moves them otherwise.
const L2_PENALTY: f64 = 1.0;
const MAX_STEPS: usize = 50;
/// The fit is done when no weight moves more than this in a step.
const CONVERGED_STEP: f64 = 1e-8;

/// The chance the view's player wins.
pub fn probability(weights: &Features, features: &Features) -> f64 {
    let score: f64 = weights.iter().zip(features).map(|(w, x)| w * x).sum();
    1.0 / (1.0 + (-score).exp())
}

/// Weights for the features chosen by `mask` (the others stay zero), e.g. the lead alone for
/// a baseline.
pub fn fit(samples: &[Sample], mask: &[bool; FEATURE_COUNT]) -> Features {
    let mut weights = [0.0; FEATURE_COUNT];
    for _ in 0..MAX_STEPS {
        let (gradient, hessian) = derivatives(samples, &weights, mask);
        let Some(step) = solve(hessian, gradient) else {
            break;
        };
        let mut largest = 0.0_f64;
        for (weight, change) in weights.iter_mut().zip(step) {
            *weight -= change;
            largest = largest.max(change.abs());
        }
        if largest < CONVERGED_STEP {
            break;
        }
    }
    weights
}

type Matrix = [[f64; FEATURE_COUNT]; FEATURE_COUNT];

/// The penalised log loss's gradient and Hessian; masked-out features get an identity row so
/// their weight stays put.
fn derivatives(
    samples: &[Sample],
    weights: &Features,
    mask: &[bool; FEATURE_COUNT],
) -> (Features, Matrix) {
    let mut gradient = [0.0; FEATURE_COUNT];
    let mut hessian = [[0.0; FEATURE_COUNT]; FEATURE_COUNT];
    for sample in samples {
        let p = probability(weights, &sample.features);
        let error = p - f64::from(u8::from(sample.won));
        let curvature = p * (1.0 - p);
        for i in 0..FEATURE_COUNT {
            gradient[i] += error * sample.features[i];
            for j in 0..FEATURE_COUNT {
                hessian[i][j] += curvature * sample.features[i] * sample.features[j];
            }
        }
    }
    for i in 0..FEATURE_COUNT {
        if mask[i] {
            gradient[i] += L2_PENALTY * weights[i];
            hessian[i][i] += L2_PENALTY;
        } else {
            gradient[i] = 0.0;
            hessian[i] = [0.0; FEATURE_COUNT];
            for row in &mut hessian {
                row[i] = 0.0;
            }
            hessian[i][i] = 1.0;
        }
    }
    (gradient, hessian)
}

/// `matrix · x = vector` by Gaussian elimination with partial pivoting; `None` if singular.
fn solve(mut matrix: Matrix, mut vector: Features) -> Option<Features> {
    for column in 0..FEATURE_COUNT {
        let pivot = (column..FEATURE_COUNT)
            .max_by(|&a, &b| matrix[a][column].abs().total_cmp(&matrix[b][column].abs()))?;
        if matrix[pivot][column].abs() < f64::EPSILON {
            return None;
        }
        matrix.swap(column, pivot);
        vector.swap(column, pivot);
        for row in column + 1..FEATURE_COUNT {
            let factor = matrix[row][column] / matrix[column][column];
            for k in column..FEATURE_COUNT {
                matrix[row][k] -= factor * matrix[column][k];
            }
            vector[row] -= factor * vector[column];
        }
    }
    let mut solution = [0.0; FEATURE_COUNT];
    for row in (0..FEATURE_COUNT).rev() {
        let known: f64 = (row + 1..FEATURE_COUNT)
            .map(|k| matrix[row][k] * solution[k])
            .sum();
        solution[row] = (vector[row] - known) / matrix[row][row];
    }
    Some(solution)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [bool; FEATURE_COUNT] = [true; FEATURE_COUNT];

    fn sample(lead: f64, won: bool) -> Sample {
        let mut features = [0.0; FEATURE_COUNT];
        features[0] = lead;
        Sample {
            seconds: 0.0,
            features,
            won,
        }
    }

    #[test]
    fn a_feature_that_predicts_wins_gets_a_positive_weight() {
        // Ahead wins three times in four, behind loses three times in four.
        let samples: Vec<Sample> = [
            (1.0, true),
            (1.0, true),
            (1.0, true),
            (1.0, false),
            (-1.0, false),
            (-1.0, false),
            (-1.0, false),
            (-1.0, true),
        ]
        .into_iter()
        .map(|(lead, won)| sample(lead, won))
        .collect();
        let weights = fit(&samples, &ALL);
        let ahead = probability(&weights, &samples[0].features);
        // ln 3 ≈ 1.10 without the penalty, which weighs a lot against eight samples (≈ 0.68).
        assert!(weights[0] > 0.6 && weights[0] < 0.75, "{weights:?}");
        assert!(ahead > 0.64 && ahead < 0.68, "{ahead}");
    }

    #[test]
    fn masked_features_keep_a_zero_weight() {
        let samples = vec![sample(1.0, true), sample(-1.0, false), sample(1.0, false)];
        let mut mask = [false; FEATURE_COUNT];
        mask[1] = true;
        let weights = fit(&samples, &mask);
        assert_eq!(weights[0], 0.0);
    }

    #[test]
    fn even_features_give_even_chances() {
        let weights = fit(&[sample(1.0, true), sample(-1.0, false)], &ALL);
        assert!((probability(&weights, &[0.0; FEATURE_COUNT]) - 0.5).abs() < 1e-12);
    }
}
