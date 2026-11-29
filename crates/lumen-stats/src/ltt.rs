use crate::StatsError;
use crate::binomial::{binomial_cdf, cp_upper};
use crate::special::probability;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sentence {
    pub support: f64,
    pub flagged: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub sentences: Vec<Sentence>,
}

impl Answer {
    pub fn outcome(&self, threshold: f64) -> Option<bool> {
        let mut shown = self.sentences.iter().filter(|s| s.support >= threshold);
        let first = shown.next()?;
        Some(first.flagged || shown.any(|s| s.flagged))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThresholdGrid(Vec<f64>);

impl ThresholdGrid {
    pub fn new(points: Vec<f64>) -> Result<Self, StatsError> {
        let in_range = points.iter().all(|p| (0.0..=1.0).contains(p));
        let decreasing = points.windows(2).all(|w| w[0] > w[1]);
        if points.len() < 2 || !in_range || !decreasing {
            return Err(StatsError::InvalidGrid);
        }
        Ok(Self(points))
    }

    pub fn points(&self) -> &[f64] {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub threshold: f64,
    pub released: u64,
    pub errors: u64,
    pub upper: Option<f64>,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FixedSequence {
    pub steps: Vec<Step>,
}

impl FixedSequence {
    pub fn chosen(&self) -> Option<&Step> {
        let last = self.steps.last()?;
        if last.passed {
            return Some(last);
        }
        self.steps.iter().rev().nth(1)
    }
}

pub fn fixed_sequence(
    grid: &ThresholdGrid,
    answers: &[Answer],
    target: f64,
    delta: f64,
) -> Result<FixedSequence, StatsError> {
    probability("delta", delta)?;
    if !(0.0..1.0).contains(&target) {
        return Err(StatsError::InvalidArgument {
            name: "target",
            value: target,
        });
    }
    check_scores(answers)?;
    let mut steps = Vec::with_capacity(grid.0.len());
    for &threshold in &grid.0 {
        let step = run_step(threshold, answers, target, delta)?;
        if step.released == 0 {
            continue;
        }
        steps.push(step);
        if !step.passed {
            break;
        }
    }
    Ok(FixedSequence { steps })
}

pub(crate) fn check_scores(answers: &[Answer]) -> Result<(), StatsError> {
    answers
        .iter()
        .flat_map(|a| &a.sentences)
        .find(|s| !(0.0..=1.0).contains(&s.support))
        .map_or(Ok(()), |s| Err(StatsError::InvalidScore(s.support)))
}

fn tally(threshold: f64, answers: &[Answer]) -> (u64, u64) {
    answers
        .iter()
        .filter_map(|answer| answer.outcome(threshold))
        .fold((0, 0), |(released, errors), error| {
            (released + 1, errors + u64::from(error))
        })
}

fn run_step(
    threshold: f64,
    answers: &[Answer],
    target: f64,
    delta: f64,
) -> Result<Step, StatsError> {
    let (released, errors) = tally(threshold, answers);
    let upper = if released == 0 {
        None
    } else {
        Some(cp_upper(errors, released, delta)?)
    };
    let passed = released > 0 && target > 0.0 && binomial_cdf(errors, released, target)? <= delta;
    Ok(Step {
        threshold,
        released,
        errors,
        upper,
        passed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(sentences: &[(f64, bool)]) -> Answer {
        Answer {
            sentences: sentences
                .iter()
                .map(|&(support, flagged)| Sentence { support, flagged })
                .collect(),
        }
    }

    #[test]
    fn outcome_follows_the_released_sentences() {
        let a = answer(&[(0.9, false), (0.4, true)]);
        assert_eq!(a.outcome(0.5), Some(false));
        assert_eq!(a.outcome(0.3), Some(true));
        assert_eq!(a.outcome(0.95), None);
        assert_eq!(tally(0.3, &[a.clone(), answer(&[(0.2, true)])]), (1, 1));
    }
}
