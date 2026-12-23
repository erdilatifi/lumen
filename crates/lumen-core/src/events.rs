use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::abstain::{AbstainReason, Signals};
use crate::pack::Source;
use crate::question::{Question, Slot};
use crate::types::{Hit, Verdict};

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct StageTimings {
    pub embed_ms: f64,
    #[serde(default)]
    pub embed_queue_ms: f64,
    pub dense_ms: f64,
    pub keyword_ms: f64,
    pub fusion_ms: f64,
    pub rerank_ms: f64,
    #[serde(default)]
    pub rerank_queue_ms: f64,
    pub pack_ms: f64,
    pub first_token_ms: f64,
    pub generate_ms: f64,
    pub verify_ms: f64,
    #[serde(default)]
    pub verify_queue_ms: f64,
    #[serde(default)]
    pub plan_ms: f64,
    #[serde(default)]
    pub reader_ms: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub repair_ms: f64,
    pub total_ms: f64,
}

fn is_zero(ms: &f64) -> bool {
    *ms == 0.0
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EvidenceSpan {
    pub source_tag: String,
    pub document_id: String,
    #[serde(default = "crate::types::first_revision")]
    pub revision: u32,
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ClaimCheck {
    pub sentence_index: usize,
    pub sentence: String,
    pub start: usize,
    pub end: usize,
    pub cited: Vec<String>,
    pub verdict: Verdict,
    pub score: f32,
    pub evidence: Vec<EvidenceSpan>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmatched: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<ClaimStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer_span: Option<EvidenceSpan>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clause_decided: bool,
    #[serde(skip)]
    #[schema(ignore)]
    pub contradictions: Vec<Contradiction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CheckedClaim {
    #[serde(flatten)]
    pub claim: ClaimCheck,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<Remembered>,
}

impl std::ops::Deref for CheckedClaim {
    type Target = ClaimCheck;

    fn deref(&self) -> &ClaimCheck {
        &self.claim
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Remembered {
    pub claim_id: String,
    pub supported: bool,
    pub verified_at: i64,
    pub checker: Verdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checker_status: Option<ClaimStatus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Contradiction {
    Number,
    Negation,
    Entity,
    Unit,
    Date,
    Version,
    Identifier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClaimStatus {
    Quoted,
    Entailed,
    Partial,
    Unsupported,
    Contradicted,
    Stale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SupportStatus {
    Supported,
    Partial,
    Unsupported,
    Contradicted,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnswerStatus {
    Verified,
    #[default]
    Provisional,
    Abstained,
    Failed,
}

impl AnswerStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Provisional => "provisional",
            Self::Abstained => "abstained",
            Self::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            Self::Verified,
            Self::Provisional,
            Self::Abstained,
            Self::Failed,
        ]
        .into_iter()
        .find(|s| s.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CompletenessStatus {
    Complete,
    Partial,
    Missing,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SlotCheck {
    pub slot: Slot,
    pub in_evidence: bool,
    pub in_answer: bool,
    #[serde(default)]
    pub by_reader: bool,
    #[serde(default)]
    pub retried: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Completeness {
    pub status: CompletenessStatus,
    pub slots: Vec<SlotCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ReaderOutcome {
    pub model: String,
    pub margin: f32,
    pub span: EvidenceSpan,
    pub in_answer: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RepairStrategy {
    Quote,
    Rewrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RepairReject {
    NoCandidate,
    Instruction,
    TooLong,
    BadCitation,
    NewFact,
    NewCause,
    LostHedge,
    Duplicate,
    NotSupported,
    OffTopic,
    Remembered,
    GeneratorRefused,
    GeneratorFailed,
    Timeout,
    CheckerFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RepairOutcome {
    Repaired,
    Discarded,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RepairAttempt {
    pub strategy: RepairStrategy,
    pub text: String,
    pub evidence: Vec<EvidenceSpan>,
    pub checks: Vec<ClaimCheck>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejected: Option<RepairReject>,
    pub ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RepairRecord {
    pub sentence_index: usize,
    pub original: String,
    pub original_verdict: Verdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_status: Option<ClaimStatus>,
    pub original_evidence: Vec<EvidenceSpan>,
    pub attempts: Vec<RepairAttempt>,
    pub outcome: RepairOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generator: Option<String>,
    pub generator_calls: u32,
    pub ms: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnswerMode {
    #[default]
    Auto,
    Sources,
    Chat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnswerBasis {
    Checked,
    Mixed,
    Model,
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SectionLabel {
    Checked,
    Disagreement,
    Missing,
    Unchecked,
}

pub const UNCHECKED_TITLE: &str = "From the model, not checked";
pub const DISAGREEMENT_TITLE: &str = "Your sources disagree";
pub const MISSING_TITLE: &str = "Missing information";

impl SectionLabel {
    pub fn title(self) -> Option<&'static str> {
        match self {
            Self::Checked => None,
            Self::Disagreement => Some(DISAGREEMENT_TITLE),
            Self::Missing => Some(MISSING_TITLE),
            Self::Unchecked => Some(UNCHECKED_TITLE),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AnswerSection {
    pub label: SectionLabel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub text: String,
}

impl AnswerSection {
    pub fn new(label: SectionLabel, text: String) -> Self {
        Self {
            label,
            title: label.title().map(str::to_string),
            text,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceDateKind {
    Stated,
    Imported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SourceOrigin {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    pub document_id: String,
    pub name: String,
    pub date: String,
    pub date_kind: SourceDateKind,
}

impl SourceOrigin {
    pub fn dated(&self) -> String {
        let kind = match self.date_kind {
            SourceDateKind::Stated => "dated",
            SourceDateKind::Imported => "imported",
        };
        format!("{kind} {}", self.date)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum QueryEvent {
    Started {
        mode: AnswerMode,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conversation_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        question_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message_id: Option<String>,
    },
    Context {
        messages: usize,
        withheld: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        shortened: Vec<String>,
    },
    Sections {
        basis: AnswerBasis,
        sections: Vec<AnswerSection>,
    },
    Retrieval {
        trace_id: String,
        query: String,
        index_id: String,
        hits: Vec<Hit>,
        sources: Vec<Source>,
        signals: Signals,
        timings: StageTimings,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        question: Option<Question>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        suspect: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        origins: Vec<SourceOrigin>,
    },
    Token {
        text: String,
    },
    Citation {
        sentence_index: usize,
        source_tags: Vec<String>,
    },
    ClaimCheck(CheckedClaim),
    Abstain {
        reason: AbstainReason,
        confidence: f32,
        message: String,
    },
    Done {
        trace_id: String,
        answer: String,
        verified_answer: Option<String>,
        abstained: bool,
        confidence: f32,
        coverage: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        relevance: Option<f32>,
        generator: String,
        timings: StageTimings,
        #[serde(default)]
        status: AnswerStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        support: Option<SupportStatus>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        completeness: Option<Completeness>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reader: Option<ReaderOutcome>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        dropped: Vec<usize>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        repairs: Vec<RepairRecord>,
    },
    Error {
        message: String,
    },
}

impl QueryEvent {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Started { .. } => "started",
            Self::Context { .. } => "context",
            Self::Sections { .. } => "sections",
            Self::Retrieval { .. } => "retrieval",
            Self::Token { .. } => "token",
            Self::Citation { .. } => "citation",
            Self::ClaimCheck(_) => "claim_check",
            Self::Abstain { .. } => "abstain",
            Self::Done { .. } => "done",
            Self::Error { .. } => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AppEvent {
    Resync,
    Job {
        job_id: String,
        kind: String,
        collection_id: Option<String>,
        status: String,
        progress: f64,
    },
}

impl AppEvent {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Resync => "resync",
            Self::Job { .. } => "job",
        }
    }
}

pub const PROVISIONAL_PREFIX: &str = "Unverified draft: unsupported sentences are not removed.";
pub const DEFAULT_ABSTAIN: &str = "No answer: the evidence was too weak.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalAnswer {
    pub text: String,
    pub status: AnswerStatus,
}

impl FinalAnswer {
    pub fn display(&self) -> String {
        match self.status {
            AnswerStatus::Provisional => format!("{PROVISIONAL_PREFIX}\n\n{}", self.text),
            _ => self.text.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FinalError {
    #[error("generation failed: {0}")]
    Failed(String),
    #[error("the answer stream ended before it finished")]
    Incomplete,
}

pub fn final_answer(events: &[QueryEvent]) -> Result<FinalAnswer, FinalError> {
    let mut abstain_message = None;
    for event in events {
        match event {
            QueryEvent::Error { message } => return Err(FinalError::Failed(message.clone())),
            QueryEvent::Abstain { message, .. } => abstain_message = Some(message.clone()),
            QueryEvent::Done {
                answer,
                verified_answer,
                status,
                error,
                ..
            } => {
                return settle(Outcome {
                    status: *status,
                    answer,
                    verified_answer: verified_answer.as_deref(),
                    abstain_message: abstain_message.as_deref(),
                    error: error.as_deref(),
                });
            }
            _ => {}
        }
    }
    Err(FinalError::Incomplete)
}

pub struct Outcome<'a> {
    pub status: AnswerStatus,
    pub answer: &'a str,
    pub verified_answer: Option<&'a str>,
    pub abstain_message: Option<&'a str>,
    pub error: Option<&'a str>,
}

pub fn settle(outcome: Outcome) -> Result<FinalAnswer, FinalError> {
    let text = match outcome.status {
        AnswerStatus::Failed => {
            return Err(FinalError::Failed(
                outcome.error.unwrap_or("unknown error").into(),
            ));
        }
        AnswerStatus::Abstained => outcome.abstain_message.unwrap_or(DEFAULT_ABSTAIN),
        AnswerStatus::Verified => outcome.verified_answer.unwrap_or_default(),
        AnswerStatus::Provisional => outcome.verified_answer.unwrap_or(outcome.answer),
    };
    Ok(FinalAnswer {
        text: text.into(),
        status: outcome.status,
    })
}

#[cfg(test)]
mod final_tests {
    use super::*;

    fn done(status: AnswerStatus, verified: Option<&str>) -> QueryEvent {
        QueryEvent::Done {
            trace_id: "t".into(),
            answer: "draft. extra.".into(),
            verified_answer: verified.map(String::from),
            abstained: status == AnswerStatus::Abstained,
            confidence: 0.5,
            coverage: None,
            relevance: None,
            generator: "mock".into(),
            timings: StageTimings::default(),
            status,
            error: (status == AnswerStatus::Failed).then(|| "boom".into()),
            support: None,
            completeness: None,
            reader: None,
            dropped: Vec::new(),
            repairs: Vec::new(),
        }
    }

    fn error(message: &str) -> QueryEvent {
        QueryEvent::Error {
            message: message.into(),
        }
    }

    #[test]
    fn verified_uses_the_verified_text() {
        let out = final_answer(&[done(AnswerStatus::Verified, Some("draft."))]).unwrap();
        assert_eq!(out.text, "draft.");
        assert_eq!(out.display(), "draft.");
    }

    #[test]
    fn provisional_falls_back_to_the_draft_and_is_prefixed() {
        let out = final_answer(&[done(AnswerStatus::Provisional, None)]).unwrap();
        assert_eq!(out.text, "draft. extra.");
        assert!(out.display().starts_with(PROVISIONAL_PREFIX));
    }

    #[test]
    fn abstained_uses_the_abstain_message() {
        let abstain = QueryEvent::Abstain {
            reason: crate::abstain::AbstainReason::WeakRetrieval,
            confidence: 0.1,
            message: "too weak".into(),
        };
        let out = final_answer(&[abstain, done(AnswerStatus::Abstained, None)]).unwrap();
        assert_eq!(out.text, "too weak");
        let out = final_answer(&[done(AnswerStatus::Abstained, None)]).unwrap();
        assert_eq!(out.text, DEFAULT_ABSTAIN);
    }

    #[test]
    fn the_first_error_is_terminal() {
        let events = [error("cut"), done(AnswerStatus::Verified, Some("draft."))];
        assert_eq!(final_answer(&events), Err(FinalError::Failed("cut".into())));
    }

    #[test]
    fn a_failed_done_carries_its_error() {
        let events = [done(AnswerStatus::Failed, None)];
        assert_eq!(
            final_answer(&events),
            Err(FinalError::Failed("boom".into()))
        );
    }

    #[test]
    fn no_done_is_incomplete() {
        assert_eq!(final_answer(&[]), Err(FinalError::Incomplete));
    }

    #[test]
    fn a_missing_status_reads_as_provisional() {
        let mut value = serde_json::to_value(done(AnswerStatus::Verified, Some("a"))).unwrap();
        value.as_object_mut().unwrap().remove("status");
        let event: QueryEvent = serde_json::from_value(value).unwrap();
        assert_eq!(
            final_answer(&[event]).unwrap().status,
            AnswerStatus::Provisional
        );
    }

    #[test]
    fn status_names_round_trip() {
        for s in [
            AnswerStatus::Verified,
            AnswerStatus::Provisional,
            AnswerStatus::Abstained,
            AnswerStatus::Failed,
        ] {
            assert_eq!(AnswerStatus::parse(s.as_str()), Some(s));
        }
    }
}
