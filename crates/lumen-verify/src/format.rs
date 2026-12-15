use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa::openapi::schema::{Array, ArrayBuilder, ObjectBuilder, SchemaType, Type};

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    pub answer: String,
    pub passages: Vec<PassageInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(schema_with = sentence_spans)]
    pub answer_sentences: Option<Vec<[usize; 2]>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub citations: Vec<Citation>,
    #[serde(default)]
    pub options: Options,
}

fn sentence_spans() -> Array {
    let span = ArrayBuilder::new()
        .items(
            ObjectBuilder::new()
                .schema_type(Type::Integer)
                .minimum(Some(0)),
        )
        .min_items(Some(2))
        .max_items(Some(2));
    ArrayBuilder::new()
        .schema_type(SchemaType::from_iter([Type::Array, Type::Null]))
        .items(span)
        .build()
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum PassageInput {
    Text(String),
    Passage(Passage),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = VerifyPassage)]
pub struct Passage {
    pub id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Citation {
    pub sentence: usize,
    pub passages: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Options {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assurance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signals: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct SentenceSignals {
    pub score: f64,
    pub novel_number: bool,
    pub novel_mass: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EscalationInfo {
    pub backend: String,
    pub backend_sha256: Option<String>,
    pub low: f64,
    pub high: f64,
    pub escalated: usize,
}

impl Request {
    pub fn is_exact(&self) -> bool {
        self.options.assurance.as_deref() == Some("exact")
    }

    pub fn is_high(&self) -> bool {
        self.options.assurance.as_deref() == Some("high")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Report {
    pub format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub verifier: VerifierInfo,
    pub status: VerdictName,
    pub sentences: Vec<SentenceReport>,
    pub summary: Summary,
    pub verified_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate: Option<CertificateInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CertificateInfo {
    pub sha256: String,
    pub preset: String,
    pub alpha: f64,
    pub delta: f64,
    pub threshold: f64,
    pub released: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<MonitorInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MonitorInfo {
    pub state: String,
    pub labels: u64,
    pub e_value: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct VerifierInfo {
    pub name: String,
    pub version: String,
    pub backend: String,
    pub backend_sha256: Option<String>,
    pub calibration: Option<String>,
    pub mode: String,
    pub uncertain_margin: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assurance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escalation: Option<EscalationInfo>,
}

pub const TIER_FAST: &str = "fast";
pub const TIER_ACCURATE: &str = "accurate";
pub const TIER_LEXICAL: &str = "lexical";

impl VerifierInfo {
    pub fn tier_of(&self, sentence_backend: Option<&str>) -> &'static str {
        let answered = sentence_backend.unwrap_or(&self.backend);
        if answered == TIER_LEXICAL {
            return TIER_LEXICAL;
        }
        match &self.escalation {
            Some(e) if e.backend == answered && e.backend != self.backend => TIER_ACCURATE,
            _ => TIER_FAST,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SentenceReport {
    pub index: usize,
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub verdict: VerdictName,
    pub score: f64,
    pub probability: Option<f64>,
    pub reasons: Vec<Reason>,
    pub evidence: Vec<EvidenceReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signals: Option<SentenceSignals>,
}

impl SentenceReport {
    pub fn support(&self) -> Option<f64> {
        let uncheckable = self
            .reasons
            .iter()
            .any(|r| matches!(r, Reason::NotCheckable | Reason::UnsupportedLanguage));
        if uncheckable {
            return None;
        }
        let support = match self.verdict {
            VerdictName::Supported | VerdictName::Uncertain => self.score,
            _ => self.score - 1.0,
        };
        Some(support.max(0.0))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EvidenceReport {
    pub passage: String,
    pub start: usize,
    pub end: usize,
    pub quote: String,
    pub score: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_start: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_end: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum VerdictName {
    Supported,
    Partial,
    Unsupported,
    Contradicted,
    Uncertain,
}

impl VerdictName {
    pub const ALL: [VerdictName; 5] = [
        VerdictName::Supported,
        VerdictName::Partial,
        VerdictName::Unsupported,
        VerdictName::Contradicted,
        VerdictName::Uncertain,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            VerdictName::Supported => "supported",
            VerdictName::Partial => "partial",
            VerdictName::Unsupported => "unsupported",
            VerdictName::Contradicted => "contradicted",
            VerdictName::Uncertain => "uncertain",
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    NotCheckable,
    UnsupportedLanguage,
    LowMargin,
    WeakestClause,
    NoEntailingPassage,
    NumberMismatch,
    EntityMismatch,
    NegationMismatch,
    UnitMismatch,
    DateMismatch,
    VersionMismatch,
    IdentifierMismatch,
    NotVerbatim,
    ContextPartial,
    ContextEntity,
    ContextAttribution,
    ContextCondition,
    ContextNegation,
    ContextScope,
    ContextRepeated,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Summary {
    pub supported: usize,
    pub partial: usize,
    pub unsupported: usize,
    pub contradicted: usize,
    pub uncertain: usize,
}

impl Summary {
    pub fn count(&self, verdict: VerdictName) -> usize {
        match verdict {
            VerdictName::Supported => self.supported,
            VerdictName::Partial => self.partial,
            VerdictName::Unsupported => self.unsupported,
            VerdictName::Contradicted => self.contradicted,
            VerdictName::Uncertain => self.uncertain,
        }
    }

    pub fn add(&mut self, verdict: VerdictName) {
        let slot = match verdict {
            VerdictName::Supported => &mut self.supported,
            VerdictName::Partial => &mut self.partial,
            VerdictName::Unsupported => &mut self.unsupported,
            VerdictName::Contradicted => &mut self.contradicted,
            VerdictName::Uncertain => &mut self.uncertain,
        };
        *slot += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(backend: &str, escalation: Option<&str>) -> VerifierInfo {
        VerifierInfo {
            name: "lumen-verify".into(),
            version: "0".into(),
            backend: backend.into(),
            backend_sha256: None,
            calibration: None,
            mode: "m".into(),
            uncertain_margin: 0.0,
            assurance: None,
            escalation: escalation.map(|e| EscalationInfo {
                backend: e.into(),
                backend_sha256: None,
                low: 0.3,
                high: 0.9,
                escalated: 1,
            }),
        }
    }

    #[test]
    fn the_tier_that_answered_follows_the_sentence_backend() {
        let v = info("fast-model", Some("strong-model"));
        assert_eq!(v.tier_of(None), TIER_FAST);
        assert_eq!(v.tier_of(Some("fast-model")), TIER_FAST);
        assert_eq!(v.tier_of(Some("strong-model")), TIER_ACCURATE);
        assert_eq!(info("fast-model", None).tier_of(None), TIER_FAST);
        assert_eq!(info("lexical", None).tier_of(None), TIER_LEXICAL);
        assert_eq!(info("same", Some("same")).tier_of(Some("same")), TIER_FAST);
    }
}
