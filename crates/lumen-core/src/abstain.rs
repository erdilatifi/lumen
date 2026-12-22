use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
pub struct Signals {
    pub top_score: f32,
    pub gap: f32,
    pub coverage: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reader_margin: Option<f32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
pub struct CurvePoint {
    pub threshold: f32,
    pub coverage: f32,
    pub risk: f32,
    pub risk_upper: Option<f32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RiskKind {
    #[default]
    Marginal,
    Selective,
}

impl RiskKind {
    pub fn is_marginal(&self) -> bool {
        *self == Self::Marginal
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Calibration {
    pub bias: f32,
    pub w_top: f32,
    pub w_gap: f32,
    pub w_coverage: f32,
    #[serde(default)]
    pub w_reader: f32,
    pub threshold: f32,
    pub retrieval_floor: f32,
    pub target_risk: f32,
    #[serde(default, skip_serializing_if = "RiskKind::is_marginal")]
    pub risk_kind: RiskKind,
    pub calibrated: bool,
    pub calibration_cases: usize,
    pub source: String,
    #[serde(default)]
    pub curve: Vec<CurvePoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract: Option<RiskContract>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RiskContract {
    pub target_risk: f32,
    pub confidence: f32,
    pub cost_ratio: f32,
    pub threshold: Option<f32>,
    pub bound: Option<f32>,
    pub guarantee: String,
    pub assumption: String,
    pub failure: String,
    pub calibration_run: String,
    pub questions: usize,
    pub created_at: String,
    pub recalibrate_after_days: u32,
    pub recalibrate_corpus_change: f32,
}

impl RiskContract {
    pub fn certified(&self) -> bool {
        self.threshold.is_some()
    }

    pub fn governs(&self, threshold: f32) -> bool {
        self.threshold.is_none_or(|t| (t - threshold).abs() < 1e-4)
    }
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            bias: -6.0,
            w_top: 6.0,
            w_gap: 4.0,
            w_coverage: 4.0,
            w_reader: 0.0,
            threshold: 0.5,
            retrieval_floor: 0.35,
            target_risk: 0.05,
            risk_kind: RiskKind::Marginal,
            calibrated: false,
            calibration_cases: 0,
            source: "uncalibrated defaults".into(),
            curve: Vec::new(),
            contract: None,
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
    MissingSlot,
}

impl AbstainReason {
    pub fn all() -> impl Iterator<Item = Self> {
        std::iter::successors(Some(Self::WeakRetrieval), |reason| reason.next())
    }

    fn next(self) -> Option<Self> {
        match self {
            Self::WeakRetrieval => Some(Self::UnsupportedAnswer),
            Self::UnsupportedAnswer => Some(Self::NoEvidence),
            Self::NoEvidence => Some(Self::UnmentionedTerm),
            Self::UnmentionedTerm => Some(Self::OffTopic),
            Self::OffTopic => Some(Self::MissingSlot),
            Self::MissingSlot => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::WeakRetrieval => "weak_retrieval",
            Self::UnsupportedAnswer => "unsupported_answer",
            Self::NoEvidence => "no_evidence",
            Self::UnmentionedTerm => "unmentioned_term",
            Self::OffTopic => "off_topic",
            Self::MissingSlot => "missing_slot",
        }
    }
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
        let z = self.bias
            + self.w_top * s.top_score
            + self.w_gap * s.gap
            + self.w_coverage * coverage
            + self.w_reader * s.reader_margin.unwrap_or(0.0);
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
    fn reason_names_match_the_wire_format() {
        for reason in [
            AbstainReason::WeakRetrieval,
            AbstainReason::UnsupportedAnswer,
            AbstainReason::NoEvidence,
            AbstainReason::UnmentionedTerm,
            AbstainReason::OffTopic,
            AbstainReason::MissingSlot,
        ] {
            assert_eq!(serde_json::to_value(reason).unwrap(), reason.name());
        }
    }

    #[test]
    fn confidence_rises_with_evidence() {
        let c = Calibration::default();
        let weak = c.confidence(&Signals {
            top_score: 0.2,
            gap: 0.0,
            coverage: Some(0.0),
            reader_margin: None,
        });
        let strong = c.confidence(&Signals {
            top_score: 0.9,
            gap: 0.2,
            coverage: Some(1.0),
            reader_margin: None,
        });
        assert!(strong > weak);
        assert!(
            c.after_generation(&Signals {
                top_score: 0.9,
                gap: 0.2,
                coverage: Some(1.0),
                reader_margin: None,
            })
            .answer
        );
        assert!(
            !c.after_generation(&Signals {
                top_score: 0.2,
                gap: 0.0,
                coverage: Some(0.0),
                reader_margin: None,
            })
            .answer
        );
    }

    #[test]
    fn a_contract_governs_only_its_certified_threshold() {
        let mut contract = RiskContract {
            target_risk: 0.1,
            confidence: 0.95,
            cost_ratio: 5.0,
            threshold: None,
            bound: None,
            guarantee: "No threshold keeps wrong answers at or below 10%.".into(),
            assumption: "exchangeable".into(),
            failure: "a wrong answer".into(),
            calibration_run: "m11-b".into(),
            questions: 126,
            created_at: "2026-11-16T19:44:12Z".into(),
            recalibrate_after_days: 30,
            recalibrate_corpus_change: 0.1,
        };
        assert!(!contract.certified());
        assert!(contract.governs(0.844));
        contract.threshold = Some(0.9);
        assert!(contract.certified());
        assert!(contract.governs(0.9));
        assert!(!contract.governs(0.844));
    }

    #[test]
    fn a_calibration_without_a_contract_reads_and_writes_without_one() {
        let json = serde_json::to_value(Calibration::default()).unwrap();
        assert!(json.get("contract").is_none());
        let back: Calibration = serde_json::from_value(json).unwrap();
        assert!(back.contract.is_none());
    }

    #[test]
    fn a_stored_calibration_without_a_risk_kind_is_marginal() {
        let stored = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../benchmarks/results/rust-synth-a3-context-calibration.json"
        ))
        .unwrap();
        let back: Calibration = serde_json::from_str(&stored).unwrap();
        assert_eq!(back.risk_kind, RiskKind::Marginal);
        assert_eq!(back.threshold, 0.844_126_8);
        assert!(
            serde_json::to_value(&back)
                .unwrap()
                .get("risk_kind")
                .is_none()
        );
        let selective = Calibration {
            risk_kind: RiskKind::Selective,
            ..back
        };
        let json = serde_json::to_value(selective).unwrap();
        assert_eq!(json["risk_kind"], "selective");
    }

    #[test]
    fn abstains_before_generation_on_weak_retrieval() {
        let c = Calibration::default();
        let d = c.before_generation(
            &Signals {
                top_score: 0.1,
                gap: 0.0,
                coverage: None,
                reader_margin: None,
            },
            true,
        );
        assert_eq!(d.reason, Some(AbstainReason::WeakRetrieval));
        let d = c.before_generation(
            &Signals {
                top_score: 0.9,
                gap: 0.0,
                coverage: None,
                reader_margin: None,
            },
            false,
        );
        assert_eq!(d.reason, Some(AbstainReason::NoEvidence));
    }
}
