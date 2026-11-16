use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::abstain::{AbstainReason, Signals};
use crate::pack::Source;
use crate::types::{Hit, Verdict};

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct StageTimings {
    pub embed_ms: f64,
    pub dense_ms: f64,
    pub keyword_ms: f64,
    pub fusion_ms: f64,
    pub rerank_ms: f64,
    pub pack_ms: f64,
    pub first_token_ms: f64,
    pub generate_ms: f64,
    pub verify_ms: f64,
    pub total_ms: f64,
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
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum QueryEvent {
    Retrieval {
        trace_id: String,
        query: String,
        index_id: String,
        hits: Vec<Hit>,
        sources: Vec<Source>,
        signals: Signals,
        timings: StageTimings,
    },
    Token {
        text: String,
    },
    Citation {
        sentence_index: usize,
        source_tags: Vec<String>,
    },
    ClaimCheck(ClaimCheck),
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
    },
    Error {
        message: String,
    },
}

impl QueryEvent {
    pub fn name(&self) -> &'static str {
        match self {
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
