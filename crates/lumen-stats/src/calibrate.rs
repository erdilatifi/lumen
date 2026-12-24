use crate::{Answer, Sentence, StatsError, ThresholdGrid, fixed_sequence};

const EDGE: f64 = 1e-6;
const NEWTON_STEPS: usize = 50;
const EM_STEPS: usize = 200;

pub const VENN_ABERS_MIN_LABELS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Labelled {
    pub score: f64,
    pub label: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Platt {
    pub alpha: f64,
    pub beta: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlattPrior {
    pub mean: Platt,
    pub sd_alpha: f64,
    pub sd_beta: f64,
}

impl Default for PlattPrior {
    fn default() -> Self {
        Self {
            mean: Platt {
                alpha: 1.0,
                beta: 0.0,
            },
            sd_alpha: 1.0,
            sd_beta: 1.0,
        }
    }
}

pub fn logit(p: f64) -> f64 {
    let p = p.clamp(EDGE, 1.0 - EDGE);
    (p / (1.0 - p)).ln()
}

pub fn sigmoid(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

impl Platt {
    pub fn probability(&self, score: f64) -> f64 {
        sigmoid(self.alpha * logit(score) + self.beta)
    }
}

fn check(points: &[Labelled]) -> Result<(), StatsError> {
    points
        .iter()
        .find(|p| !(0.0..=1.0).contains(&p.score))
        .map_or(Ok(()), |p| Err(StatsError::InvalidScore(p.score)))
}

fn objective(points: &[Labelled], prior: &PlattPrior, m: Platt) -> f64 {
    let penalty = (m.alpha - prior.mean.alpha).powi(2) / (2.0 * prior.sd_alpha.powi(2))
        + (m.beta - prior.mean.beta).powi(2) / (2.0 * prior.sd_beta.powi(2));
    points.iter().fold(penalty, |total, p| {
        let z = m.alpha * logit(p.score) + m.beta;
        let y = f64::from(u8::from(p.label));
        total + z.max(0.0) - z * y + (-z.abs()).exp().ln_1p()
    })
}

pub fn fit_platt(points: &[Labelled], prior: &PlattPrior) -> Result<Platt, StatsError> {
    check(points)?;
    for (name, sd) in [("sd_alpha", prior.sd_alpha), ("sd_beta", prior.sd_beta)] {
        if sd <= 0.0 || !sd.is_finite() {
            return Err(StatsError::InvalidArgument { name, value: sd });
        }
    }
    let precision = (prior.sd_alpha.powi(-2), prior.sd_beta.powi(-2));
    let mut m = prior.mean;
    let mut best = objective(points, prior, m);
    for _ in 0..NEWTON_STEPS {
        let mut g = (
            (m.alpha - prior.mean.alpha) * precision.0,
            (m.beta - prior.mean.beta) * precision.1,
        );
        let mut h = (precision.0, 0.0, precision.1);
        for p in points {
            let x = logit(p.score);
            let q = sigmoid(m.alpha * x + m.beta);
            let r = q - f64::from(u8::from(p.label));
            let w = q * (1.0 - q);
            g.0 += r * x;
            g.1 += r;
            h.0 += w * x * x;
            h.1 += w * x;
            h.2 += w;
        }
        let det = h.0 * h.2 - h.1 * h.1;
        if det <= 0.0 {
            break;
        }
        let step = ((h.2 * g.0 - h.1 * g.1) / det, (h.0 * g.1 - h.1 * g.0) / det);
        let mut scale = 1.0;
        let next = loop {
            let candidate = Platt {
                alpha: m.alpha - scale * step.0,
                beta: m.beta - scale * step.1,
            };
            let value = objective(points, prior, candidate);
            if value <= best {
                break Some((candidate, value));
            }
            scale *= 0.5;
            if scale < 1e-6 {
                break None;
            }
        };
        let Some((candidate, value)) = next else {
            break;
        };
        let moved = (candidate.alpha - m.alpha).abs() + (candidate.beta - m.beta).abs();
        m = candidate;
        best = value;
        if moved < 1e-10 {
            break;
        }
    }
    Ok(m)
}

fn isotonic_at(points: &[Labelled], score: f64, label: bool) -> f64 {
    let mut all: Vec<Labelled> = points.to_vec();
    all.push(Labelled { score, label });
    all.sort_by(|a, b| a.score.total_cmp(&b.score));
    let mut blocks: Vec<(f64, f64, f64, f64)> = Vec::new();
    let mut i = 0;
    while i < all.len() {
        let mut j = i;
        let mut positive = 0.0;
        while j < all.len() && all[j].score == all[i].score {
            positive += f64::from(u8::from(all[j].label));
            j += 1;
        }
        let mut block = (positive, (j - i) as f64, all[i].score, all[i].score);
        while blocks
            .last()
            .is_some_and(|b| b.0 * block.1 >= block.0 * b.1)
        {
            if let Some(previous) = blocks.pop() {
                block = (
                    block.0 + previous.0,
                    block.1 + previous.1,
                    previous.2,
                    block.3,
                );
            }
        }
        blocks.push(block);
        i = j;
    }
    blocks
        .iter()
        .find(|b| score >= b.2 && score <= b.3)
        .map_or(f64::from(u8::from(label)), |b| b.0 / b.1)
}

pub fn venn_abers(points: &[Labelled], score: f64) -> Result<Option<(f64, f64)>, StatsError> {
    check(points)?;
    if !(0.0..=1.0).contains(&score) {
        return Err(StatsError::InvalidScore(score));
    }
    if points.len() < VENN_ABERS_MIN_LABELS {
        return Ok(None);
    }
    Ok(Some((
        isotonic_at(points, score, false),
        isotonic_at(points, score, true),
    )))
}

fn wrong_and_answered(points: &[Labelled], threshold: f64) -> (usize, usize) {
    points
        .iter()
        .filter(|p| p.score >= threshold)
        .fold((0, 0), |(wrong, answered), p| {
            (wrong + usize::from(!p.label), answered + 1)
        })
}

pub fn marginal_risk(points: &[Labelled], threshold: f64) -> Option<f64> {
    let (wrong, _) = wrong_and_answered(points, threshold);
    (!points.is_empty()).then_some(wrong as f64 / points.len() as f64)
}

pub fn selective_risk(points: &[Labelled], threshold: f64) -> Option<f64> {
    let (wrong, answered) = wrong_and_answered(points, threshold);
    (answered > 0).then_some(wrong as f64 / answered as f64)
}

pub fn selective_threshold(
    grid: &ThresholdGrid,
    points: &[Labelled],
    target: f64,
    delta: f64,
) -> Result<Option<f64>, StatsError> {
    let answers: Vec<Answer> = points
        .iter()
        .map(|p| Answer {
            sentences: vec![Sentence {
                support: p.score,
                flagged: !p.label,
            }],
        })
        .collect();
    let sequence = fixed_sequence(grid, &answers, target, delta)?;
    Ok(sequence.chosen().map(|step| step.threshold))
}

pub fn em_prevalence(probabilities: &[f64], trained_on: f64) -> f64 {
    let pi0 = trained_on.clamp(0.01, 0.99);
    if probabilities.is_empty() {
        return pi0;
    }
    let mut pi = pi0;
    for _ in 0..EM_STEPS {
        let next = probabilities
            .iter()
            .map(|&p| {
                let up = pi / pi0 * p;
                let down = (1.0 - pi) / (1.0 - pi0) * (1.0 - p);
                if up + down > 0.0 {
                    up / (up + down)
                } else {
                    pi
                }
            })
            .sum::<f64>()
            / probabilities.len() as f64;
        let next = next.clamp(0.01, 0.99);
        let moved = (next - pi).abs();
        pi = next;
        if moved < 1e-9 {
            break;
        }
    }
    pi
}

pub fn label_shift(model: Platt, prevalence: f64, trained_on: f64) -> Platt {
    let pi0 = trained_on.clamp(0.01, 0.99);
    Platt {
        alpha: model.alpha,
        beta: model.beta + logit(prevalence) - logit(pi0),
    }
}

pub fn brier(model: Platt, points: &[Labelled]) -> Option<f64> {
    if points.is_empty() {
        return None;
    }
    Some(
        points
            .iter()
            .map(|p| (model.probability(p.score) - f64::from(u8::from(p.label))).powi(2))
            .sum::<f64>()
            / points.len() as f64,
    )
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn points(n: usize, seed: u64, alpha: f64, beta: f64) -> Vec<Labelled> {
        let mut rng = fastrand::Rng::with_seed(seed);
        (0..n)
            .map(|_| {
                let score = 0.02 + 0.96 * rng.f64();
                let p = sigmoid(alpha * logit(score) + beta);
                Labelled {
                    score,
                    label: rng.f64() < p,
                }
            })
            .collect()
    }

    #[test]
    fn marginal_and_selective_risk_match_the_python_fixture() {
        let fixture = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../python/tests/fixtures/selective_risk.json"
        ))
        .unwrap();
        let case: serde_json::Value = serde_json::from_str(&fixture).unwrap();
        let number = |v: &serde_json::Value| v.as_f64().unwrap();
        let points: Vec<Labelled> = case["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| {
                let score = number(&g["score"]);
                let wrong = g["wrong"].as_u64().unwrap();
                (0..g["count"].as_u64().unwrap()).map(move |i| Labelled {
                    score,
                    label: i >= wrong,
                })
            })
            .collect();
        let share = |v: &serde_json::Value| Some(number(&v[0]) / number(&v[1]));
        for row in case["risks"].as_array().unwrap() {
            let t = number(&row["threshold"]);
            assert_eq!(marginal_risk(&points, t), share(&row["marginal"]));
            assert_eq!(selective_risk(&points, t), share(&row["selective"]));
        }
        let grid = case["grid"]
            .as_array()
            .unwrap()
            .iter()
            .map(number)
            .collect();
        let grid = ThresholdGrid::new(grid).unwrap();
        for row in case["chosen"].as_array().unwrap() {
            let found = selective_threshold(
                &grid,
                &points,
                number(&row["target"]),
                number(&case["delta"]),
            );
            assert_eq!(found.unwrap(), row["threshold"].as_f64());
        }
    }

    #[test]
    fn map_stays_at_the_prior_without_labels_and_moves_with_many() {
        let prior = PlattPrior::default();
        assert_eq!(fit_platt(&[], &prior).unwrap(), prior.mean);
        let found = fit_platt(&points(4000, 7, 0.6, -0.8), &prior).unwrap();
        assert!((found.alpha - 0.6).abs() < 0.1, "{found:?}");
        assert!((found.beta + 0.8).abs() < 0.15, "{found:?}");
    }

    #[test]
    fn venn_abers_needs_fifty_labels_and_brackets_the_rate() {
        assert_eq!(venn_abers(&points(49, 1, 1.0, 0.0), 0.5).unwrap(), None);
        let found = venn_abers(&points(2000, 1, 1.0, 0.0), 0.8).unwrap();
        let (low, high) = found.unwrap();
        assert!(low <= high);
        assert!(low > 0.65 && high < 0.95, "{low} {high}");
    }

    #[test]
    fn em_recovers_a_shifted_prevalence() {
        let model = Platt {
            alpha: 1.0,
            beta: 0.0,
        };
        let mut rng = fastrand::Rng::with_seed(3);
        let probabilities: Vec<f64> = (0..3000)
            .map(|_| {
                let positive = rng.f64() < 0.8;
                let score: f64 = if positive { 0.7 } else { 0.3 };
                model.probability(score)
            })
            .collect();
        let pi = em_prevalence(&probabilities, 0.5);
        assert!(pi > 0.8, "{pi}");
        assert!(label_shift(model, pi, 0.5).beta > 0.0);
    }

    proptest! {
        #[test]
        fn venn_abers_is_ordered_and_monotone(seed in 0u64..200) {
            let cal = points(80, seed, 1.0, 0.0);
            let low = venn_abers(&cal, 0.1).unwrap().unwrap();
            let high = venn_abers(&cal, 0.9).unwrap().unwrap();
            prop_assert!(low.0 <= low.1);
            prop_assert!(high.0 <= high.1);
            prop_assert!(low.0 <= high.0 && low.1 <= high.1);
        }

        #[test]
        fn platt_is_monotone_in_the_score(seed in 0u64..100) {
            let found = fit_platt(&points(60, seed, 1.2, 0.3), &PlattPrior::default()).unwrap();
            prop_assert!(found.alpha > 0.0);
            prop_assert!(found.probability(0.9) > found.probability(0.1));
        }
    }
}
