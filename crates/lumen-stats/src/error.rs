use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Error)]
pub enum StatsError {
    #[error("{name} must lie in (0, 1), got {value}")]
    InvalidProbability { name: &'static str, value: f64 },
    #[error("{name} must be a finite number in its domain, got {value}")]
    InvalidArgument { name: &'static str, value: f64 },
    #[error("sample is empty")]
    EmptySample,
    #[error("count {k} exceeds sample size {n}")]
    CountExceedsSample { k: u64, n: u64 },
    #[error("support score {0} is not in [0, 1]")]
    InvalidScore(f64),
    #[error("threshold grid needs at least 2 points, inside [0, 1] and strictly decreasing")]
    InvalidGrid,
    #[error("observation {0} is not in [0, 1]")]
    InvalidObservation(f64),
    #[error("series did not converge")]
    NoConvergence,
    #[error("required sample size exceeds {0}")]
    SampleTooLarge(u64),
    #[error("control tier {tier} has {have} controls, needs at least {need}")]
    TooFewControls { tier: String, have: u64, need: u64 },
    #[error("controls are {controls} of {sentences} sentences, above the 20% cap")]
    ControlsOverCap { controls: u64, sentences: u64 },
    #[error("{missed} missed controls exceed {controls} controls")]
    MissedExceedsControls { missed: u64, controls: u64 },
    #[error("{labelled} labels but {predictions} predictions")]
    LengthMismatch { labelled: usize, predictions: usize },
    #[error("no strata given")]
    EmptyStrata,
    #[error("no bet detects the alternative within {within} labels")]
    NoDetection { within: u64 },
}
