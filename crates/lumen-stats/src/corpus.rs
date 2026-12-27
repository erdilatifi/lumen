use crate::StatsError;
use crate::certificate::Plan;
use crate::ltt::{Sentence, ThresholdGrid};
use crate::special::probability;

pub const RISK_LEVELS: [f64; 12] = [
    0.002, 0.005, 0.01, 0.02, 0.03, 0.04, 0.05, 0.075, 0.1, 0.15, 0.2, 0.3,
];
pub const MIN_PILOT_CONTRADICTIONS: usize = 10;
const MAD_TO_SD: f64 = 1.482_602_218_505_602;

pub fn standardize(raw: &[f64]) -> Result<Vec<f64>, StatsError> {
    finite(raw)?;
    let centre = median(raw.to_vec());
    let spread = MAD_TO_SD * median(raw.iter().map(|s| (s - centre).abs()).collect());
    if spread <= 0.0 {
        return Err(StatsError::InvalidArgument {
            name: "score spread",
            value: spread,
        });
    }
    Ok(raw.iter().map(|s| (s - centre) / spread).collect())
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        0.5 * (values[mid - 1] + values[mid])
    }
}

fn finite(scores: &[f64]) -> Result<(), StatsError> {
    if scores.is_empty() {
        return Err(StatsError::EmptySample);
    }
    match scores.iter().find(|s| !s.is_finite()) {
        Some(&value) => Err(StatsError::InvalidArgument {
            name: "score",
            value,
        }),
        None => Ok(()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Model {
    mu: f64,
    prior: f64,
}

impl Model {
    pub fn new(mu: f64, prior: f64) -> Result<Self, StatsError> {
        probability("prior", prior)?;
        if !(mu > 0.0 && mu.is_finite()) {
            return Err(StatsError::InvalidArgument {
                name: "mu",
                value: mu,
            });
        }
        Ok(Self { mu, prior })
    }

    pub fn fit(contradiction_scores: &[f64], pilot_claims: usize) -> Result<Self, StatsError> {
        let found = contradiction_scores.len();
        if found < MIN_PILOT_CONTRADICTIONS || found >= pilot_claims {
            return Err(StatsError::InvalidArgument {
                name: "pilot contradictions",
                value: found as f64,
            });
        }
        finite(contradiction_scores)?;
        let mu = contradiction_scores.iter().sum::<f64>() / found as f64;
        Self::new(mu, found as f64 / pilot_claims as f64)
    }

    pub fn mu(&self) -> f64 {
        self.mu
    }

    pub fn prior(&self) -> f64 {
        self.prior
    }

    pub fn reading(&self, scores: &[f64], budget: usize) -> Result<Reading, StatsError> {
        finite(scores)?;
        if budget == 0 {
            return Err(StatsError::InvalidArgument {
                name: "budget",
                value: 0.0,
            });
        }
        let (order, rest) = split_order(scores, budget);
        let ratio = |i: usize| self.mu * scores[i] - 0.5 * self.mu * self.mu;
        let mut unread = rest
            .iter()
            .fold(f64::NEG_INFINITY, |sum, &i| log_add(sum, ratio(i)));
        let odds = (self.prior / (1.0 - self.prior)).ln() - (scores.len() as f64).ln();
        let risk_of = |unread: f64| 1.0 / (1.0 + (-(odds + unread)).exp());
        let mut risk = vec![risk_of(unread)];
        for &i in order.iter().rev() {
            unread = log_add(unread, ratio(i));
            risk.push(risk_of(unread));
        }
        risk.reverse();
        Ok(Reading { order, risk })
    }
}

pub fn reading_order(scores: &[f64], budget: usize) -> Vec<usize> {
    split_order(scores, budget).0
}

fn split_order(scores: &[f64], budget: usize) -> (Vec<usize>, Vec<usize>) {
    let ahead = |&a: &usize, &b: &usize| scores[b].total_cmp(&scores[a]).then(a.cmp(&b));
    let mut order: Vec<usize> = (0..scores.len()).collect();
    let reads = budget.min(order.len());
    if reads < order.len() {
        order.select_nth_unstable_by(reads, ahead);
    }
    let rest = order.split_off(reads);
    order.sort_by(ahead);
    (order, rest)
}

fn log_add(a: f64, b: f64) -> f64 {
    let (high, low) = if a > b { (a, b) } else { (b, a) };
    if low == f64::NEG_INFINITY {
        return high;
    }
    high + (low - high).exp().ln_1p()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorpusVerdict {
    Contradicted { passage: usize, reads: usize },
    Certified { reads: usize },
    Undetermined,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    order: Vec<usize>,
    risk: Vec<f64>,
}

impl Reading {
    pub fn order(&self) -> &[usize] {
        &self.order
    }

    pub fn risk(&self) -> &[f64] {
        &self.risk
    }

    pub fn reads_to(&self, threshold: f64) -> Option<usize> {
        self.risk.iter().position(|r| 1.0 - r >= threshold)
    }

    pub fn calibration_sentence(
        &self,
        flags: impl FnMut(usize) -> bool,
        corpus_contradicts: bool,
    ) -> Sentence {
        let clean = self
            .order
            .iter()
            .copied()
            .position(flags)
            .unwrap_or(self.order.len());
        Sentence {
            support: 1.0 - self.risk[clean],
            flagged: corpus_contradicts,
        }
    }

    pub fn check(&self, threshold: f64, mut flags: impl FnMut(usize) -> bool) -> CorpusVerdict {
        let Some(needed) = self.reads_to(threshold) else {
            return CorpusVerdict::Undetermined;
        };
        for (read, &passage) in self.order[..needed].iter().enumerate() {
            if flags(passage) {
                return CorpusVerdict::Contradicted {
                    passage,
                    reads: read + 1,
                };
            }
        }
        CorpusVerdict::Certified { reads: needed }
    }
}

pub fn pilot_grid(
    plan: Plan,
    pilot_support: &[f64],
    calibration_claims: usize,
    assumed_miss: f64,
) -> Result<Option<ThresholdGrid>, StatsError> {
    if pilot_support.is_empty() {
        return Err(StatsError::EmptySample);
    }
    let points: Vec<f64> = RISK_LEVELS.iter().map(|level| 1.0 - level).collect();
    for (start, &point) in points.iter().enumerate() {
        let released = pilot_support.iter().filter(|&&s| s >= point).count();
        if released == 0 {
            continue;
        }
        let share = released as f64 / pilot_support.len() as f64;
        if plan.sample_size(share, 1, assumed_miss)? <= calibration_claims as u64 {
            let from = start.min(points.len() - 2);
            return ThresholdGrid::new(points[from..].to_vec()).map(Some);
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scores() -> Vec<f64> {
        (0..400)
            .map(|i| ((i * 37) % 101) as f64 / 25.0 - 2.0)
            .collect()
    }

    #[test]
    fn risk_matches_the_direct_sum() {
        let model = Model::new(3.0, 0.3).unwrap();
        let scores = scores();
        let reading = model.reading(&scores, 20).unwrap();
        assert_eq!(reading.order().len(), 20);
        assert_eq!(reading.risk().len(), 21);
        for (t, &risk) in reading.risk().iter().enumerate() {
            let read = &reading.order()[..t];
            let unread: f64 = scores
                .iter()
                .enumerate()
                .filter(|(i, _)| !read.contains(i))
                .map(|(_, s)| (3.0 * s - 4.5).exp())
                .sum();
            let odds = 0.3 / 0.7 * unread / scores.len() as f64;
            assert!((risk - odds / (1.0 + odds)).abs() < 1e-12, "t={t}");
        }
        assert!(reading.risk().windows(2).all(|w| w[0] >= w[1]));
        let top = reading.order();
        assert!(top.windows(2).all(|w| scores[w[0]] >= scores[w[1]]));
    }

    #[test]
    fn reading_the_whole_corpus_leaves_no_risk() {
        let model = Model::new(3.0, 0.3).unwrap();
        let reading = model.reading(&[0.0, 1.0, 40.0], 10).unwrap();
        assert_eq!(reading.order(), [2, 1, 0]);
        assert!(reading.risk()[0] > 0.999);
        assert_eq!(reading.risk()[3], 0.0);
    }

    #[test]
    fn the_live_check_agrees_with_calibration() {
        let model = Model::new(3.0, 0.3).unwrap();
        let reading = model.reading(&scores(), 30).unwrap();
        for flagged_at in (0..30).map(Some).chain([None]) {
            let flags = |p: usize| flagged_at.is_some_and(|at| reading.order()[at] == p);
            let support = reading.calibration_sentence(flags, false).support;
            for level in RISK_LEVELS {
                let threshold = 1.0 - level;
                let certified = matches!(
                    reading.check(threshold, flags),
                    CorpusVerdict::Certified { .. }
                );
                assert_eq!(certified, support >= threshold, "{flagged_at:?} {level}");
            }
        }
    }

    #[test]
    fn standardize_centres_on_the_median() {
        let z = standardize(&[1.0, 2.0, 3.0, 4.0, 100.0]).unwrap();
        assert_eq!(z[2], 0.0);
        assert!((z[3] - 1.0 / MAD_TO_SD).abs() < 1e-15);
        assert!(standardize(&[1.0, 1.0, 1.0]).is_err());
        assert!(standardize(&[f64::NAN]).is_err());
    }

    #[test]
    fn bad_inputs_are_refused() {
        assert!(Model::new(0.0, 0.3).is_err());
        assert!(Model::new(3.0, 1.0).is_err());
        assert!(Model::fit(&[3.0; 9], 50).is_err());
        assert!(Model::fit(&[3.0; 10], 10).is_err());
        let model = Model::fit(&[3.0; 10], 40).unwrap();
        assert_eq!((model.mu(), model.prior()), (3.0, 0.25));
        assert!(model.reading(&[1.0], 0).is_err());
        assert!(model.reading(&[], 5).is_err());
    }

    #[test]
    fn pilot_grid_starts_where_enough_is_released() {
        let plan = Plan::certified();
        let support: Vec<f64> = (0..100).map(|i| if i < 50 { 0.992 } else { 0.5 }).collect();
        let grid = pilot_grid(plan, &support, 1000, 0.0).unwrap().unwrap();
        assert_eq!(grid.points()[0], 1.0 - 0.01);
        assert_eq!(pilot_grid(plan, &support, 100, 0.0).unwrap(), None);
        assert_eq!(pilot_grid(plan, &[0.1], 1000, 0.0).unwrap(), None);
    }
}
