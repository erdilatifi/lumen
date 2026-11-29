use crate::StatsError;
use crate::binomial::{cp_upper, required_n};
use crate::ltt::{Answer, FixedSequence, Step, ThresholdGrid, fixed_sequence, tally};
use crate::noise::{ControlTier, MissBound, miss_bound};
use crate::special::probability;

pub const ASSUMED_MISS_RATES: [f64; 4] = [0.0, 0.05, 0.10, 0.20];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    pub alpha: f64,
    pub delta: f64,
}

impl Plan {
    pub fn new(alpha: f64, delta: f64) -> Result<Self, StatsError> {
        probability("alpha", alpha)?;
        probability("delta", delta)?;
        Ok(Self { alpha, delta })
    }

    pub fn certified() -> Self {
        Self {
            alpha: 0.05,
            delta: 0.05,
        }
    }

    pub fn high() -> Self {
        Self {
            alpha: 0.01,
            delta: 0.01,
        }
    }

    pub fn sample_size(
        &self,
        release_share: f64,
        planned_errors: u64,
        assumed_miss: f64,
    ) -> Result<u64, StatsError> {
        if !(release_share > 0.0 && release_share <= 1.0) {
            return Err(StatsError::InvalidArgument {
                name: "release_share",
                value: release_share,
            });
        }
        check_miss(assumed_miss)?;
        let released = required_n(
            planned_errors,
            self.alpha * (1.0 - assumed_miss),
            self.delta / 2.0,
        )?;
        Ok((released as f64 / release_share).ceil() as u64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    Certified { step: Step, released_share: f64 },
    NotCertifiable { certifiable_alpha: Option<f64> },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sensitivity {
    pub assumed_miss: f64,
    pub verdict: Verdict,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Certificate {
    pub plan: Plan,
    pub miss: MissBound,
    pub target: f64,
    pub sequence: FixedSequence,
    pub verdict: Verdict,
    pub sampled: u64,
    pub sensitivity: Vec<Sensitivity>,
}

pub fn certify(
    plan: Plan,
    grid: &ThresholdGrid,
    answers: &[Answer],
    tiers: &[ControlTier; 2],
) -> Result<Certificate, StatsError> {
    let plan = Plan::new(plan.alpha, plan.delta)?;
    if answers.is_empty() {
        return Err(StatsError::EmptySample);
    }
    let miss = miss_bound(tiers, plan.delta / 4.0)?;
    let (target, sequence, verdict) = run(plan, grid, answers, miss.upper)?;
    let sensitivity = ASSUMED_MISS_RATES
        .iter()
        .map(|&assumed_miss| {
            run(plan, grid, answers, assumed_miss).map(|(_, _, verdict)| Sensitivity {
                assumed_miss,
                verdict,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Certificate {
        plan,
        miss,
        target,
        sequence,
        verdict,
        sampled: answers.len() as u64,
        sensitivity,
    })
}

fn run(
    plan: Plan,
    grid: &ThresholdGrid,
    answers: &[Answer],
    miss: f64,
) -> Result<(f64, FixedSequence, Verdict), StatsError> {
    let delta = plan.delta / 2.0;
    let target = (plan.alpha * (1.0 - miss)).max(0.0);
    let sequence = fixed_sequence(grid, answers, target, delta)?;
    let verdict = match sequence.chosen() {
        Some(step) => Verdict::Certified {
            step: *step,
            released_share: step.released as f64 / answers.len() as f64,
        },
        None => Verdict::NotCertifiable {
            certifiable_alpha: certifiable_alpha(grid, answers, miss, delta)?,
        },
    };
    Ok((target, sequence, verdict))
}

fn certifiable_alpha(
    grid: &ThresholdGrid,
    answers: &[Answer],
    miss: f64,
    delta: f64,
) -> Result<Option<f64>, StatsError> {
    let (released, errors) = tally(grid.points()[0], answers);
    if released == 0 || miss >= 1.0 {
        return Ok(None);
    }
    Ok(Some(cp_upper(errors, released, delta)? / (1.0 - miss)))
}

fn check_miss(miss: f64) -> Result<(), StatsError> {
    if (0.0..1.0).contains(&miss) {
        Ok(())
    } else {
        Err(StatsError::InvalidArgument {
            name: "assumed_miss",
            value: miss,
        })
    }
}
