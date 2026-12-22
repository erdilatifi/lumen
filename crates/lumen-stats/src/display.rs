use std::collections::{BTreeMap, BTreeSet};

use crate::StatsError;
use crate::calibrate::{Labelled, Platt, PlattPrior, fit_platt};
use crate::gate::mix;

pub const FIRST_LOOK: usize = 50;
pub const FOLDS: usize = 5;
pub const LOWER_BOUND_Z: f64 = 1.96;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayLabel<'a> {
    pub score: f64,
    pub label: bool,
    pub answer: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Shown,
    TooFewLabels,
    TooFewAnswers,
    OneClass,
    SlopeNotPositive,
    NoProvenGain,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gain {
    pub mean: f64,
    pub standard_error: f64,
}

impl Gain {
    pub fn lower(&self) -> f64 {
        self.mean - LOWER_BOUND_Z * self.standard_error
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub fit: Platt,
    pub gain: Option<Gain>,
    pub labels: usize,
    pub answers: usize,
    pub decision: Decision,
}

impl Look {
    pub fn probability(&self, score: f64) -> Option<f64> {
        (self.decision == Decision::Shown && (0.0..=1.0).contains(&score))
            .then(|| self.fit.probability(score))
    }
}

pub fn due(labels: usize, last_look: Option<usize>) -> Option<usize> {
    let doublings = (labels / FIRST_LOOK).checked_ilog2()?;
    let reached = FIRST_LOOK << doublings;
    last_look
        .is_none_or(|last| reached > last)
        .then_some(reached)
}

pub fn fit(labels: &[DisplayLabel]) -> Result<Platt, StatsError> {
    fit_platt(&points(labels, |_| true), &PlattPrior::default())
}

pub fn look(labels: &[DisplayLabel]) -> Result<Look, StatsError> {
    let model = fit(labels)?;
    let folds = folds(labels);
    let answers = folds.len();
    let supported = labels.iter().filter(|l| l.label).count();
    let gain = if answers < FOLDS {
        None
    } else {
        Some(cross_validated_gain(labels, &folds)?)
    };
    let decision = if labels.len() < FIRST_LOOK {
        Decision::TooFewLabels
    } else if supported == 0 || supported == labels.len() {
        Decision::OneClass
    } else if model.alpha <= 0.0 {
        Decision::SlopeNotPositive
    } else {
        match gain {
            None => Decision::TooFewAnswers,
            Some(gain) if gain.lower() > 0.0 => Decision::Shown,
            Some(_) => Decision::NoProvenGain,
        }
    };
    Ok(Look {
        fit: model,
        gain,
        labels: labels.len(),
        answers,
        decision,
    })
}

fn points(labels: &[DisplayLabel], keep: impl Fn(&DisplayLabel) -> bool) -> Vec<Labelled> {
    labels
        .iter()
        .filter(|l| keep(l))
        .map(|l| Labelled {
            score: l.score,
            label: l.label,
        })
        .collect()
}

fn spread(answer: &str) -> u64 {
    let mut state = answer
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    mix(&mut state)
}

fn folds<'a>(labels: &[DisplayLabel<'a>]) -> BTreeMap<&'a str, usize> {
    let ordered: BTreeSet<(u64, &str)> = labels
        .iter()
        .map(|l| (spread(l.answer), l.answer))
        .collect();
    ordered
        .into_iter()
        .enumerate()
        .map(|(rank, (_, answer))| (answer, rank % FOLDS))
        .collect()
}

fn cross_validated_gain(
    labels: &[DisplayLabel],
    folds: &BTreeMap<&str, usize>,
) -> Result<Gain, StatsError> {
    let prior = PlattPrior::default();
    let models = (0..FOLDS)
        .map(|fold| fit_platt(&points(labels, |l| folds[l.answer] != fold), &prior))
        .collect::<Result<Vec<_>, _>>()?;
    let gains: Vec<f64> = labels
        .iter()
        .map(|l| {
            let truth = f64::from(u8::from(l.label));
            let shown = models[folds[l.answer]].probability(l.score);
            (l.score - truth).powi(2) - (shown - truth).powi(2)
        })
        .collect();
    let n = labels.len() as f64;
    let mean = gains.iter().sum::<f64>() / n;
    let mut by_answer: BTreeMap<&str, f64> = BTreeMap::new();
    for (label, gain) in labels.iter().zip(&gains) {
        *by_answer.entry(label.answer).or_default() += gain - mean;
    }
    let answers = by_answer.len() as f64;
    let squares: f64 = by_answer.values().map(|total| total.powi(2)).sum();
    Ok(Gain {
        mean,
        standard_error: (answers / (answers - 1.0) * squares).sqrt() / n,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibrate::{logit, sigmoid};

    type Row = (f64, bool, String);

    fn rows(n: usize, per_answer: usize, seed: u64, truth: impl Fn(f64) -> f64) -> Vec<Row> {
        let mut rng = fastrand::Rng::with_seed(seed);
        (0..n)
            .map(|i| {
                let score = 0.02 + 0.96 * rng.f64();
                let label = rng.f64() < truth(score);
                (score, label, format!("answer-{}", i / per_answer))
            })
            .collect()
    }

    fn view(rows: &[Row]) -> Vec<DisplayLabel<'_>> {
        rows.iter()
            .map(|(score, label, answer)| DisplayLabel {
                score: *score,
                label: *label,
                answer,
            })
            .collect()
    }

    fn overconfident(score: f64) -> f64 {
        sigmoid(logit(score) + 4.0)
    }

    fn decide(rows: &[Row]) -> Decision {
        look(&view(rows)).unwrap().decision
    }

    #[test]
    fn looks_happen_at_fifty_and_then_at_each_doubling() {
        assert_eq!(due(0, None), None);
        assert_eq!(due(49, None), None);
        assert_eq!(due(50, None), Some(50));
        assert_eq!(due(99, None), Some(50));
        assert_eq!(due(130, None), Some(100));
        assert_eq!(due(99, Some(50)), None);
        assert_eq!(due(100, Some(50)), Some(100));
        assert_eq!(due(199, Some(100)), None);
        assert_eq!(due(400, Some(200)), Some(400));
        assert_eq!(due(799, Some(400)), None);
        assert_eq!(due(800, Some(400)), Some(800));
        assert_eq!(due(60, Some(400)), None);
    }

    #[test]
    fn fifty_labels_of_a_badly_scaled_score_pass_and_forty_nine_do_not() {
        let rows = rows(50, 1, 4, overconfident);
        let found = look(&view(&rows)).unwrap();
        assert_eq!(found.decision, Decision::Shown, "{found:?}");
        assert!(found.gain.unwrap().lower() > 0.0);
        assert_eq!((found.labels, found.answers), (50, 50));
        assert!(found.probability(0.5).unwrap() > 0.7);
        let short = look(&view(&rows[..49])).unwrap();
        assert_eq!(short.decision, Decision::TooFewLabels);
        assert_eq!(short.probability(0.5), None);
    }

    #[test]
    fn a_score_that_is_already_right_rarely_passes() {
        let shown = (0..1000)
            .filter(|seed| decide(&rows(50, 3, *seed, |s| s)) == Decision::Shown)
            .count();
        assert!(shown < 80, "{shown} of 1000");
        assert_eq!(decide(&rows(400, 3, 1, |s| s)), Decision::NoProvenGain);
    }

    #[test]
    fn the_lower_bound_is_the_mean_minus_1_96_standard_errors() {
        let gain = |mean| Gain {
            mean,
            standard_error: 0.01,
        };
        assert!((gain(0.02).lower() - 0.0004).abs() < 1e-12);
        assert!(gain(0.0197).lower() > 0.0);
        assert!(gain(0.0195).lower() < 0.0);
    }

    #[test]
    fn related_claims_count_as_one_answer() {
        let mut rows = rows(50, 1, 4, overconfident);
        for (i, row) in rows.iter_mut().enumerate() {
            row.2 = format!("answer-{}", i % 4);
        }
        assert_eq!(decide(&rows), Decision::TooFewAnswers);

        let single = self::rows(12, 1, 3, overconfident);
        let repeat = |own_answer: bool| -> Vec<Row> {
            (0..5)
                .flat_map(|copy| {
                    single.iter().map(move |(score, label, answer)| {
                        let answer = if own_answer {
                            format!("{answer}-{copy}")
                        } else {
                            answer.clone()
                        };
                        (*score, *label, answer)
                    })
                })
                .collect()
        };
        let error = |rows: &[Row]| look(&view(rows)).unwrap().gain.unwrap().standard_error;
        assert!(error(&repeat(false)) > 1.5 * error(&repeat(true)));
    }

    #[test]
    fn one_class_or_a_reversed_score_never_passes() {
        assert_eq!(decide(&rows(80, 1, 2, |_| 1.0)), Decision::OneClass);
        assert_eq!(decide(&rows(80, 1, 2, |_| 0.0)), Decision::OneClass);
        let reversed = rows(200, 1, 2, |s| sigmoid(-2.0 * logit(s)));
        let found = look(&view(&reversed)).unwrap();
        assert!(found.gain.unwrap().lower() > 0.0, "{found:?}");
        assert_eq!(found.decision, Decision::SlopeNotPositive);
        assert_eq!(found.probability(0.5), None);
    }

    #[test]
    fn folds_keep_answers_whole_and_balanced_in_any_order() {
        let mut rows = rows(90, 3, 5, |s| s);
        let first = look(&view(&rows)).unwrap();
        let before = folds(&view(&rows))
            .into_iter()
            .map(|(answer, fold)| (answer.to_owned(), fold))
            .collect::<Vec<_>>();
        rows.reverse();
        let labels = view(&rows);
        let after = folds(&labels);
        assert_eq!(after.len(), 30);
        for fold in 0..FOLDS {
            assert_eq!(after.values().filter(|f| **f == fold).count(), 6);
        }
        assert!(before.iter().all(|(a, f)| after[a.as_str()] == *f));
        let second = look(&labels).unwrap();
        assert_eq!(first.decision, second.decision);
        let (a, b) = (first.gain.unwrap(), second.gain.unwrap());
        assert!((a.mean - b.mean).abs() < 1e-9);
        assert!((a.standard_error - b.standard_error).abs() < 1e-9);
    }

    #[test]
    fn a_mostly_supported_collection_is_fitted_near_its_own_share() {
        let rows = rows(400, 1, 9, |s| sigmoid(0.5 * logit(s) + 2.2));
        let labels = view(&rows);
        let share = labels.iter().filter(|l| l.label).count() as f64 / 400.0;
        let model = fit(&labels).unwrap();
        let mean = labels
            .iter()
            .map(|l| model.probability(l.score))
            .sum::<f64>()
            / 400.0;
        assert!(share > 0.83, "{share}");
        assert!((mean - share).abs() < 0.02, "{mean} against {share}");
    }

    #[test]
    fn a_score_that_is_not_a_number_is_refused() {
        let mut rows = rows(60, 1, 4, overconfident);
        let found = look(&view(&rows)).unwrap();
        for score in [f64::NAN, -0.1, 1.1, f64::INFINITY] {
            assert_eq!(found.probability(score), None);
        }
        rows[3].0 = f64::NAN;
        assert!(matches!(
            look(&view(&rows)),
            Err(StatsError::InvalidScore(_))
        ));
    }

    #[test]
    fn no_labels_give_the_prior_and_no_number() {
        let found = look(&[]).unwrap();
        assert_eq!(found.fit, PlattPrior::default().mean);
        assert_eq!(found.gain, None);
        assert_eq!(found.decision, Decision::TooFewLabels);
    }
}
