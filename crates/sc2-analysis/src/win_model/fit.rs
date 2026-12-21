//! Logistic regression without an intercept, fitted by Newton's method with a small L2 penalty.
//! A few dozen inputs and some million moments converge in a handful of steps, so no library
//! is needed; each step's sums are split over the CPU's threads.

use super::Sample;
use super::features::{FeatureSpec, Norms};

/// Keeps weights finite when an input separates the samples perfectly (tiny test sets), and
/// barely moves them otherwise.
const L2_PENALTY: f64 = 1.0;
const MAX_STEPS: usize = 50;
/// The fit is done when no weight moves more than this in a step.
const CONVERGED_STEP: f64 = 1e-8;
/// Below this many samples per thread, splitting costs more than it saves.
const MIN_SAMPLES_PER_THREAD: usize = 20_000;

/// The chance the view's player wins.
pub fn probability(weights: &[f64], inputs: &[f64]) -> f64 {
    let score: f64 = weights.iter().zip(inputs).map(|(w, x)| w * x).sum();
    1.0 / (1.0 + (-score).exp())
}

/// Weights for `spec`'s inputs, `norms` taken out first where the spec says so.
pub fn fit(samples: &[Sample], spec: FeatureSpec, norms: &Norms) -> Vec<f64> {
    let count = spec.len();
    let mut weights = vec![0.0; count];
    for _ in 0..MAX_STEPS {
        let (mut gradient, mut hessian) = derivatives(samples, spec, norms, &weights);
        for i in 0..count {
            gradient[i] += L2_PENALTY * weights[i];
            hessian[i][i] += L2_PENALTY;
        }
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

type Matrix = Vec<Vec<f64>>;

/// The log loss's gradient and Hessian, summed over the samples on several threads.
fn derivatives(
    samples: &[Sample],
    spec: FeatureSpec,
    norms: &Norms,
    weights: &[f64],
) -> (Vec<f64>, Matrix) {
    let available = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = (samples.len() / MIN_SAMPLES_PER_THREAD).clamp(1, available);
    let chunk = samples.len().div_ceil(threads).max(1);
    let parts: Vec<(Vec<f64>, Matrix)> = std::thread::scope(|scope| {
        let handles: Vec<_> = samples
            .chunks(chunk)
            .map(|part| scope.spawn(move || partial_derivatives(part, spec, norms, weights)))
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("a fit thread panicked"))
            .collect()
    });
    let count = weights.len();
    let mut gradient = vec![0.0; count];
    let mut hessian = vec![vec![0.0; count]; count];
    for (part_gradient, part_hessian) in parts {
        for i in 0..count {
            gradient[i] += part_gradient[i];
            for j in 0..count {
                hessian[i][j] += part_hessian[i][j];
            }
        }
    }
    (gradient, hessian)
}

fn partial_derivatives(
    samples: &[Sample],
    spec: FeatureSpec,
    norms: &Norms,
    weights: &[f64],
) -> (Vec<f64>, Matrix) {
    let count = weights.len();
    let mut gradient = vec![0.0; count];
    let mut hessian = vec![vec![0.0; count]; count];
    let mut inputs = Vec::with_capacity(count);
    for sample in samples {
        spec.inputs(norms, sample.races, &sample.point, &mut inputs);
        let p = probability(weights, &inputs);
        let error = p - f64::from(u8::from(sample.won));
        let curvature = p * (1.0 - p);
        for i in 0..count {
            gradient[i] += error * inputs[i];
            // Symmetric: fill one triangle here, mirror it below.
            for j in 0..=i {
                hessian[i][j] += curvature * inputs[i] * inputs[j];
            }
        }
    }
    for i in 0..count {
        for j in 0..i {
            hessian[j][i] = hessian[i][j];
        }
    }
    (gradient, hessian)
}

/// `matrix · x = vector` by Gaussian elimination with partial pivoting; `None` if singular.
fn solve(mut matrix: Matrix, mut vector: Vec<f64>) -> Option<Vec<f64>> {
    let count = vector.len();
    for column in 0..count {
        let pivot = (column..count)
            .max_by(|&a, &b| matrix[a][column].abs().total_cmp(&matrix[b][column].abs()))?;
        if matrix[pivot][column].abs() < f64::EPSILON {
            return None;
        }
        matrix.swap(column, pivot);
        vector.swap(column, pivot);
        for row in column + 1..count {
            let factor = matrix[row][column] / matrix[column][column];
            for k in column..count {
                matrix[row][k] -= factor * matrix[column][k];
            }
            vector[row] -= factor * vector[column];
        }
    }
    let mut solution = vec![0.0; count];
    for row in (0..count).rev() {
        let known: f64 = (row + 1..count).map(|k| matrix[row][k] * solution[k]).sum();
        solution[row] = (vector[row] - known) / matrix[row][row];
    }
    Some(solution)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win_model::features::{BASE_COUNT, RawPoint};
    use sc2_model::Race;

    fn sample(lead: f32, won: bool) -> Sample {
        let mut base = [0.0; BASE_COUNT];
        base[0] = lead;
        Sample {
            point: RawPoint {
                seconds: 0.0,
                base,
                supply_total: 0.0,
            },
            races: (Race::Protoss, Race::Protoss),
            won,
        }
    }

    #[test]
    fn an_input_that_predicts_wins_gets_a_positive_weight() {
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
        let weights = fit(&samples, FeatureSpec::LEAD_ONLY, &Norms::default());
        let ahead = probability(&weights, &[1.0]);
        // ln 3 ≈ 1.10 without the penalty, which weighs a lot against eight samples (≈ 0.68).
        assert!(weights[0] > 0.6 && weights[0] < 0.75, "{weights:?}");
        assert!(ahead > 0.64 && ahead < 0.68, "{ahead}");
    }

    #[test]
    fn even_inputs_give_even_chances() {
        let samples = [sample(1.0, true), sample(-1.0, false)];
        let weights = fit(&samples, FeatureSpec::V1, &Norms::default());
        assert_eq!(weights.len(), FeatureSpec::V1.len());
        assert!((probability(&weights, &vec![0.0; weights.len()]) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn splitting_over_threads_sums_the_same() {
        let samples: Vec<Sample> = (0..50_000)
            .map(|index| sample((index % 7) as f32 - 3.0, index % 3 != 0))
            .collect();
        let weights = vec![0.1; FeatureSpec::V1.len()];
        let norms = Norms::default();
        let (split, _) = derivatives(&samples, FeatureSpec::V1, &norms, &weights);
        let (whole, _) = partial_derivatives(&samples, FeatureSpec::V1, &norms, &weights);
        for (a, b) in split.iter().zip(&whole) {
            assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} vs {b}");
        }
    }
}
