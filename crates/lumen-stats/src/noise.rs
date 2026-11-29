use crate::StatsError;
use crate::binomial::cp_upper;
use crate::special::probability;

const MIN_CONTROLS: u64 = 60;
const MAX_CONTROL_SHARE: f64 = 0.2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlBatch {
    pub controls: u64,
    pub missed: u64,
    pub sentences: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlTier {
    pub name: String,
    pub batches: Vec<ControlBatch>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MissBound {
    pub upper: f64,
    pub binding_tier: usize,
    pub per_tier: [f64; 2],
}

pub fn miss_bound(tiers: &[ControlTier; 2], delta_tier: f64) -> Result<MissBound, StatsError> {
    probability("delta", delta_tier)?;
    let per_tier = [
        tier_bound(&tiers[0], delta_tier)?,
        tier_bound(&tiers[1], delta_tier)?,
    ];
    let binding_tier = usize::from(per_tier[1] > per_tier[0]);
    Ok(MissBound {
        upper: per_tier[binding_tier],
        binding_tier,
        per_tier,
    })
}

fn tier_bound(tier: &ControlTier, delta: f64) -> Result<f64, StatsError> {
    let (mut controls, mut missed) = (0_u64, 0_u64);
    for batch in &tier.batches {
        check_batch(batch)?;
        controls += batch.controls;
        missed += batch.missed;
    }
    if controls < MIN_CONTROLS {
        return Err(StatsError::TooFewControls {
            tier: tier.name.clone(),
            have: controls,
            need: MIN_CONTROLS,
        });
    }
    cp_upper(missed, controls, delta)
}

fn check_batch(batch: &ControlBatch) -> Result<(), StatsError> {
    if batch.missed > batch.controls {
        return Err(StatsError::MissedExceedsControls {
            missed: batch.missed,
            controls: batch.controls,
        });
    }
    if batch.controls as f64 > MAX_CONTROL_SHARE * batch.sentences as f64 {
        return Err(StatsError::ControlsOverCap {
            controls: batch.controls,
            sentences: batch.sentences,
        });
    }
    Ok(())
}
