use lumen_core::events::{AnswerStatus, ClaimCheck, RepairRecord, StageTimings};
use lumen_core::pack::Source;
use lumen_core::span::{Anchor, Span};
use lumen_core::types::Hit;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TraceRecord {
    pub id: String,
    pub collection_id: Option<String>,
    pub index_id: Option<String>,
    pub kind: String,
    pub origin: String,
    pub query: String,
    pub answer: Option<String>,
    pub abstained: bool,
    pub confidence: Option<f32>,
    pub coverage: Option<f32>,
    pub top_score: Option<f32>,
    pub generator: Option<String>,
    pub timings: StageTimings,
    pub hits: Vec<Hit>,
    pub sources: Vec<Source>,
    pub claims: Vec<ClaimCheck>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repairs: Vec<RepairRecord>,
    pub abstain: Option<serde_json::Value>,
    pub status: Option<AnswerStatus>,
    pub shown_answer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completeness_note: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TraceSummary {
    pub id: String,
    pub collection_id: Option<String>,
    pub kind: String,
    pub origin: String,
    pub query: String,
    pub abstained: bool,
    pub status: Option<AnswerStatus>,
    pub confidence: Option<f32>,
    pub coverage: Option<f32>,
    pub top_score: Option<f32>,
    pub total_ms: f64,
    pub feedback: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Feedback {
    pub id: String,
    pub trace_id: String,
    pub verdict: String,
    pub note: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Job {
    pub id: String,
    pub kind: String,
    pub collection_id: Option<String>,
    pub status: String,
    pub progress: f64,
    pub message: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EvalSet {
    pub id: String,
    pub collection_id: String,
    pub name: String,
    pub description: Option<String>,
    pub case_count: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EvalCase {
    pub id: String,
    pub eval_set_id: String,
    pub question: String,
    pub answer: Option<String>,
    pub gold_spans: Vec<Span>,
    pub anchors: Vec<Anchor>,
    pub kind: String,
    pub source: String,
    pub split: String,
    pub stale: bool,
    pub review: String,
    pub trace_id: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Experiment {
    pub id: String,
    pub name: String,
    pub collection_id: Option<String>,
    pub eval_set_id: Option<String>,
    pub stage: String,
    pub data_source: String,
    pub notes: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RunResult {
    pub id: String,
    pub experiment_id: String,
    pub config_name: String,
    pub config: serde_json::Value,
    pub metrics: serde_json::Value,
    pub intervals: serde_json::Value,
    pub latency_p50_ms: Option<f64>,
    pub latency_p95_ms: Option<f64>,
    pub cost: Option<f64>,
    pub per_case: Option<serde_json::Value>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AuditEvent {
    pub id: i64,
    pub at: i64,
    pub actor: String,
    pub method: String,
    pub path: String,
    pub status: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiKey {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub revoked: bool,
    pub last_used_at: Option<i64>,
    pub created_at: i64,
    #[serde(default)]
    pub groups: Vec<String>,
    #[serde(default)]
    pub role: Role,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Reader,
    #[default]
    Editor,
    Admin,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Reader => "reader",
            Role::Editor => "editor",
            Role::Admin => "admin",
        }
    }

    pub fn default_for(groups: &[String]) -> Role {
        if groups.iter().any(|g| g == "*") {
            Role::Admin
        } else {
            Role::Editor
        }
    }
}

impl std::str::FromStr for Role {
    type Err = lumen_core::Error;

    fn from_str(s: &str) -> lumen_core::Result<Role> {
        match s.trim().to_ascii_lowercase().as_str() {
            "reader" => Ok(Role::Reader),
            "editor" => Ok(Role::Editor),
            "admin" => Ok(Role::Admin),
            other => Err(lumen_core::Error::Invalid(format!(
                "role `{other}` is not one of reader, editor, admin"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Cluster {
    pub id: usize,
    pub label: String,
    pub terms: Vec<String>,
    pub centroid: [f32; 3],
    pub size: usize,
}

#[derive(Debug, Clone)]
pub struct Projection {
    pub index_id: String,
    pub method: String,
    pub chunk_pks: Vec<u64>,
    pub positions: Vec<u16>,
    pub assignment: Vec<u16>,
    pub bounds: [f32; 6],
    pub clusters: Vec<Cluster>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Prompt {
    pub name: String,
    pub version: i64,
    pub body: String,
    pub content_hash: String,
    pub created_at: i64,
}
