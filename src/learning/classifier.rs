//! Logistic regression on sparse vectors, trained one example at a time.

use super::features::{Sparse, BUCKETS};
use super::words::mix;

#[derive(Debug, Clone)]
pub struct Example<'a> {
    pub vector: &'a Sparse,
    pub yes: bool,
    /// How much the example counts.
    pub weight: f32,
}

/// A weight for every place in the vocabulary. Above zero speaks for yes.
#[derive(Debug, Clone)]
pub struct Linear {
    pub weights: Vec<f32>,
    pub bias: f32,
}

const ROUNDS: usize = 10;
/// Pulls weights to zero, so that no word counts for more than the examples show.
const DECAY: f32 = 1e-5;
const FIRST_STEP: f32 = 8.0;

impl Linear {
    pub fn score(&self, vector: &Sparse) -> f32 {
        let sum: f32 = vector
            .iter()
            .map(|(at, w)| self.weights[*at as usize] * w)
            .sum();
        sum + self.bias
    }

    /// The same examples always give the same model.
    pub fn train(examples: &[Example<'_>]) -> Self {
        let mut weights = vec![0f32; BUCKETS];
        // The weights are `weights * scale`, so that decay touches one number instead of all.
        let mut scale = 1f32;
        let mut bias = 0f32;
        let mut order: Vec<usize> = (0..examples.len()).collect();
        let mut seen = 0f32;
        for round in 0..ROUNDS {
            order.sort_unstable_by_key(|i| mix(((round as u64) << 32) ^ *i as u64 ^ 0x5bd1));
            for i in &order {
                let Example {
                    vector,
                    yes,
                    weight,
                } = &examples[*i];
                let dot: f32 = vector.iter().map(|(at, w)| weights[*at as usize] * w).sum();
                let score = dot * scale + bias;
                let wanted = if *yes { 1.0 } else { 0.0 };
                let chance = 1.0 / (1.0 + (-score).exp());
                // Shrinks towards the end, when little is left to learn.
                let step = FIRST_STEP / (1.0 + 4.0 * seen / examples.len() as f32);
                let change = (step * weight).min(FIRST_STEP) * (wanted - chance);
                scale *= 1.0 - step * DECAY;
                for (at, w) in vector.iter() {
                    weights[*at as usize] += change * w / scale;
                }
                bias += change * 0.05;
                seen += 1.0;
            }
        }
        for w in &mut weights {
            *w *= scale;
        }
        Self { weights, bias }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_which_word_matters() {
        let yes: Sparse = vec![(1, 0.7), (2, 0.7)];
        let no: Sparse = vec![(1, 0.7), (3, 0.7)];
        let example = |vector, yes| Example {
            vector,
            yes,
            weight: 1.0,
        };
        let examples: Vec<_> = (0..20)
            .map(|i| example(if i % 2 == 0 { &yes } else { &no }, i % 2 == 0))
            .collect();
        let model = Linear::train(&examples);
        assert!(model.score(&yes) > 1.0 && model.score(&no) < -1.0);
        assert!(model.weights[2] > 0.0 && model.weights[3] < 0.0);
        assert!(model.weights[1].abs() < model.weights[2].abs() / 4.0);
        assert_eq!(model.weights, Linear::train(&examples).weights);
    }
}
