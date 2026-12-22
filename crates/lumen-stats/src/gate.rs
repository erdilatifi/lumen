use crate::StatsError;
use crate::binomial::{binomial_cdf, cp_upper};
use crate::special::probability;

pub const DEFAULT_THRESHOLD: f64 = 0.02;
pub const DEFAULT_NOISE: f64 = 0.01;
pub const DEFAULT_QUERY_BUDGET: u32 = 20;
pub const HOLDOUT_SHARE: f64 = 0.3;
pub const HOLDOUT_MIN: usize = 100;
pub const NOISE_FLOOR: f64 = 0.055;
pub const NOISE_STRESS: f64 = 0.15;

pub(crate) fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn laplace(state: &mut u64, scale: f64) -> f64 {
    let u = (mix(state) >> 11) as f64 / (1u64 << 53) as f64 - 0.5;
    -scale * u.signum() * (1.0 - 2.0 * u.abs()).max(f64::MIN_POSITIVE).ln()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholdout {
    pub threshold: f64,
    pub noise: f64,
    pub seed: u64,
}

impl Thresholdout {
    pub fn answer(&self, query: u32, slot: u32, train: f64, holdout: f64) -> f64 {
        let mut state = self
            .seed
            .wrapping_add(u64::from(query) << 32)
            .wrapping_add(u64::from(slot));
        let barrier = self.threshold + laplace(&mut state, 2.0 * self.noise);
        if (train - holdout).abs() > barrier + laplace(&mut state, 4.0 * self.noise) {
            holdout + laplace(&mut state, self.noise)
        } else {
            train
        }
    }
}

pub fn mcnemar_one_sided(wins: u64, losses: u64) -> Result<f64, StatsError> {
    let n = wins + losses;
    if wins == 0 {
        return Ok(1.0);
    }
    Ok((1.0 - binomial_cdf(wins - 1, n, 0.5)?).max(0.0))
}

pub fn risk_upper(errors: u64, released: u64, delta: f64) -> Result<f64, StatsError> {
    probability("delta", delta)?;
    if released == 0 {
        return Ok(1.0);
    }
    cp_upper(errors.min(released), released, delta)
}

pub fn probes_caught(scores: &[f64], cut: f64) -> usize {
    scores.iter().filter(|s| **s < cut).count()
}

pub fn probe_gate(scores: &[f64], champion: f64, candidate: f64) -> bool {
    probes_caught(scores, candidate) >= probes_caught(scores, champion)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholdout_returns_the_training_value_when_they_agree() {
        let t = Thresholdout {
            threshold: 0.1,
            noise: 0.001,
            seed: 1,
        };
        assert_eq!(t.answer(0, 0, 0.30, 0.31), 0.30);
        let far = t.answer(0, 0, 0.30, 0.80);
        assert!((far - 0.80).abs() < 0.05, "{far}");
        assert_eq!(far, t.answer(0, 0, 0.30, 0.80));
    }

    #[test]
    fn a_looser_cut_that_lets_a_probe_through_fails_the_probe_gate() {
        let scores = [0.2, 0.55, 0.9];
        assert!(probe_gate(&scores, 0.5, 0.7));
        assert!(!probe_gate(&scores, 0.6, 0.5));
        assert!(probe_gate(&[], 0.6, 0.1));
    }

    #[test]
    fn mcnemar_is_exact() {
        assert_eq!(mcnemar_one_sided(0, 3).unwrap(), 1.0);
        assert!((mcnemar_one_sided(5, 0).unwrap() - 1.0 / 32.0).abs() < 1e-12);
    }

    #[test]
    fn the_noise_floor_is_above_the_cap() {
        const { assert!(NOISE_FLOOR > 0.05) };
        assert!(risk_upper(0, 10_000, 0.05).unwrap() + NOISE_FLOOR > 0.05);
    }
}
