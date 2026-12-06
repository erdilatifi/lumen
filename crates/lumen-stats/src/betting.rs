use crate::StatsError;
use crate::special::probability;

const EDGE: f64 = 1e-6;
const SPLIT: f64 = 0.05;
const MAX_BET: f64 = 0.5;

#[derive(Debug, Clone, PartialEq)]
pub struct ConfidenceSequence {
    delta: f64,
    candidates: Vec<f64>,
    log_long: Vec<f64>,
    log_short: Vec<f64>,
    excluded: Vec<bool>,
    steps: u64,
    sum: f64,
    squared_deviations: f64,
    variance: f64,
    bounds: (f64, f64),
}

impl ConfidenceSequence {
    pub fn new(delta: f64, grid_points: usize) -> Result<Self, StatsError> {
        probability("delta", delta)?;
        if grid_points < 2 {
            return Err(StatsError::InvalidArgument {
                name: "grid_points",
                value: grid_points as f64,
            });
        }
        let candidates = candidate_means(grid_points);
        Ok(Self {
            delta,
            log_long: vec![0.0; grid_points],
            log_short: vec![0.0; grid_points],
            excluded: vec![false; grid_points],
            candidates,
            steps: 0,
            sum: 0.0,
            squared_deviations: 0.0,
            variance: 0.25,
            bounds: (0.0, 1.0),
        })
    }

    pub fn observe(&mut self, x: f64) -> Result<(), StatsError> {
        check_observation(x)?;
        self.steps += 1;
        let t = self.steps as f64;
        let bet = (2.0 * (2.0 / self.delta).ln() / (self.variance * t * (t + 1.0).ln())).sqrt();
        let threshold = (1.0 / self.delta).ln();
        for (i, &m) in self.candidates.iter().enumerate() {
            self.log_long[i] += (1.0 + bet.min(MAX_BET / m) * (x - m)).ln();
            self.log_short[i] += (1.0 - bet.min(MAX_BET / (1.0 - m)) * (x - m)).ln();
            if hedged(self.log_long[i], self.log_short[i]) >= threshold {
                self.excluded[i] = true;
            }
        }
        self.sum += x;
        let mean = (0.5 + self.sum) / (t + 1.0);
        self.squared_deviations += (x - mean).powi(2);
        self.variance = (0.25 + self.squared_deviations) / (t + 1.0);
        self.bounds = self.narrowed();
        Ok(())
    }

    pub fn interval(&self) -> (f64, f64) {
        self.bounds
    }

    pub fn candidates(&self) -> &[f64] {
        &self.candidates
    }

    pub fn log_capital(&self) -> Vec<f64> {
        self.log_long
            .iter()
            .zip(&self.log_short)
            .map(|(&long, &short)| hedged(long, short))
            .collect()
    }

    fn narrowed(&self) -> (f64, f64) {
        let mut kept = self.excluded.iter().enumerate().filter(|&(_, &e)| !e);
        let Some((first, _)) = kept.next() else {
            return self.bounds;
        };
        let last = kept.next_back().map_or(first, |(i, _)| i);
        let lower = first.checked_sub(1).map_or(0.0, |i| self.candidates[i]);
        let upper = self.candidates.get(last + 1).copied().unwrap_or(1.0);
        (lower.max(self.bounds.0), upper.min(self.bounds.1))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EProcess {
    null_mean: f64,
    threshold: f64,
    steps: u64,
    sum: f64,
    squared_deviations: f64,
    mean: f64,
    variance: f64,
    log_wealth: f64,
    alarmed: bool,
}

impl EProcess {
    pub fn new(null_mean: f64, delta: f64) -> Result<Self, StatsError> {
        probability("null_mean", null_mean)?;
        probability("delta", delta)?;
        Ok(Self {
            null_mean,
            threshold: (1.0 / delta).ln(),
            steps: 0,
            sum: 0.0,
            squared_deviations: 0.0,
            mean: null_mean,
            variance: null_mean * (1.0 - null_mean),
            log_wealth: 0.0,
            alarmed: false,
        })
    }

    pub fn observe(&mut self, x: f64) -> Result<(), StatsError> {
        check_observation(x)?;
        let gap = self.mean - self.null_mean;
        let bet = (gap / (self.variance + gap * gap)).clamp(0.0, MAX_BET / self.null_mean);
        self.log_wealth += (bet * (x - self.null_mean)).ln_1p();
        self.alarmed |= self.log_wealth >= self.threshold;
        self.steps += 1;
        let t = self.steps as f64;
        self.squared_deviations += (x - self.mean).powi(2);
        self.sum += x;
        self.mean = (self.null_mean + self.sum) / (t + 1.0);
        self.variance =
            (self.null_mean * (1.0 - self.null_mean) + self.squared_deviations) / (t + 1.0);
        Ok(())
    }

    pub fn wealth(&self) -> f64 {
        self.log_wealth.exp()
    }

    pub fn alarm(&self) -> bool {
        self.alarmed
    }
}

fn candidate_means(points: usize) -> Vec<f64> {
    let geometric = points / 2;
    let uniform = points - geometric;
    let ratio = SPLIT / EDGE;
    let low = (0..geometric).map(move |i| {
        if geometric == 1 {
            EDGE
        } else {
            EDGE * ratio.powf(i as f64 / (geometric - 1) as f64)
        }
    });
    let high = (1..=uniform).map(move |j| SPLIT + (1.0 - EDGE - SPLIT) * j as f64 / uniform as f64);
    low.chain(high).collect()
}

fn hedged(log_long: f64, log_short: f64) -> f64 {
    let top = log_long.max(log_short);
    top + (0.5 * (log_long - top).exp() + 0.5 * (log_short - top).exp()).ln()
}

fn check_observation(x: f64) -> Result<(), StatsError> {
    if (0.0..=1.0).contains(&x) {
        Ok(())
    } else {
        Err(StatsError::InvalidObservation(x))
    }
}
