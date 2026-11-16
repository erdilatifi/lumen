use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
pub struct Signals {
    pub top_score: f32,
    pub gap: f32,
    pub coverage: Option<f32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
pub struct CurvePoint {
    pub threshold: f32,
    pub coverage: f32,
    pub risk: f32,
    pub risk_upper: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Calibration {
    pub bias: f32,
    pub w_top: f32,
    pub w_gap: f32,
    pub w_coverage: f32,
    pub threshold: f32,
    pub retrieval_floor: f32,
    pub target_risk: f32,
    pub calibrated: bool,
    pub calibration_cases: usize,
    pub source: String,
    #[serde(default)]
    pub curve: Vec<CurvePoint>,
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            bias: -6.0,
            w_top: 6.0,
            w_gap: 4.0,
            w_coverage: 4.0,
            threshold: 0.5,
            retrieval_floor: 0.35,
            target_risk: 0.05,
            calibrated: false,
            calibration_cases: 0,
            source: "uncalibrated defaults".into(),
            curve: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AbstainReason {
    WeakRetrieval,
    UnsupportedAnswer,
    NoEvidence,
    UnmentionedTerm,
    OffTopic,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
pub struct Decision {
    pub answer: bool,
    pub confidence: f32,
    pub reason: Option<AbstainReason>,
}

impl Calibration {
    pub fn confidence(&self, s: &Signals) -> f32 {
        let coverage = s.coverage.unwrap_or(0.5);
        let z =
            self.bias + self.w_top * s.top_score + self.w_gap * s.gap + self.w_coverage * coverage;
        1.0 / (1.0 + (-z).exp())
    }

    pub fn before_generation(&self, s: &Signals, has_evidence: bool) -> Decision {
        let confidence = self.confidence(s);
        let reason = if !has_evidence {
            Some(AbstainReason::NoEvidence)
        } else if s.top_score < self.retrieval_floor {
            Some(AbstainReason::WeakRetrieval)
        } else {
            None
        };
        Decision {
            answer: reason.is_none(),
            confidence,
            reason,
        }
    }

    pub fn after_generation(&self, s: &Signals) -> Decision {
        let confidence = self.confidence(s);
        let answer = confidence >= self.threshold;
        Decision {
            answer,
            confidence,
            reason: (!answer).then_some(AbstainReason::UnsupportedAnswer),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confidence_rises_with_evidence() {
        let c = Calibration::default();
        let weak = c.confidence(&Signals {
            top_score: 0.2,
            gap: 0.0,
            coverage: Some(0.0),
        });
        let strong = c.confidence(&Signals {
            top_score: 0.9,
            gap: 0.2,
            coverage: Some(1.0),
        });
        assert!(strong > weak);
        assert!(
            c.after_generation(&Signals {
                top_score: 0.9,
                gap: 0.2,
                coverage: Some(1.0)
            })
            .answer
        );
        assert!(
            !c.after_generation(&Signals {
                top_score: 0.2,
                gap: 0.0,
                coverage: Some(0.0)
            })
            .answer
        );
    }

    #[test]
    fn abstains_before_generation_on_weak_retrieval() {
        let c = Calibration::default();
        let d = c.before_generation(
            &Signals {
                top_score: 0.1,
                gap: 0.0,
                coverage: None,
            },
            true,
        );
        assert_eq!(d.reason, Some(AbstainReason::WeakRetrieval));
        let d = c.before_generation(
            &Signals {
                top_score: 0.9,
                gap: 0.0,
                coverage: None,
            },
            false,
        );
        assert_eq!(d.reason, Some(AbstainReason::NoEvidence));
    }
}
