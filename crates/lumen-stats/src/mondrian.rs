use crate::StatsError;
use crate::certificate::{Certificate, Plan, certify};
use crate::ltt::{Answer, ThresholdGrid};
use crate::noise::ControlTier;

#[derive(Debug, Clone, PartialEq)]
pub struct Stratum {
    pub name: String,
    pub answers: Vec<Answer>,
    pub tiers: [ControlTier; 2],
}

pub fn certify_strata(
    plan: Plan,
    grid: &ThresholdGrid,
    strata: &[Stratum],
    simultaneous: bool,
) -> Result<Vec<(String, Certificate)>, StatsError> {
    if strata.is_empty() {
        return Err(StatsError::EmptyStrata);
    }
    let plan = if simultaneous {
        Plan::new(plan.alpha, plan.delta / strata.len() as f64)?
    } else {
        plan
    };
    strata
        .iter()
        .map(|s| Ok((s.name.clone(), certify(plan, grid, &s.answers, &s.tiers)?)))
        .collect()
}
