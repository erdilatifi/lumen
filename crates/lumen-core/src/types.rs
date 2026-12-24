use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum LlmPolicy {
    #[default]
    LocalOnly,
    RemoteAllowed,
    AskEachTime,
    NoLlm,
}

impl LlmPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LocalOnly => "local_only",
            Self::RemoteAllowed => "remote_allowed",
            Self::AskEachTime => "ask_each_time",
            Self::NoLlm => "no_llm",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "remote_allowed" => Self::RemoteAllowed,
            "ask_each_time" => Self::AskEachTime,
            "no_llm" => Self::NoLlm,
            _ => Self::LocalOnly,
        }
    }

    fn strictness(self) -> u8 {
        match self {
            Self::RemoteAllowed => 0,
            Self::AskEachTime => 1,
            Self::LocalOnly => 2,
            Self::NoLlm => 3,
        }
    }

    pub fn strictest(self, other: Self) -> Self {
        std::cmp::max_by_key(self, other, |policy| policy.strictness())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ModelOffer {
    pub provider: String,
    pub name: String,
    pub model: String,
    pub local: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub llm_policy: LlmPolicy,
    pub default_index_id: Option<String>,
    pub document_count: i64,
    pub created_at: i64,
    #[serde(default)]
    pub read_groups: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocKind {
    Markdown,
    Html,
    Code,
    Text,
}

impl DocKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Html => "html",
            Self::Code => "code",
            Self::Text => "text",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "markdown" => Self::Markdown,
            "html" => Self::Html,
            "code" => Self::Code,
            _ => Self::Text,
        }
    }
}

pub const FIRST_REVISION: u32 = 1;

pub fn first_revision() -> u32 {
    FIRST_REVISION
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Document {
    pub id: String,
    pub collection_id: String,
    pub uri: String,
    pub title: String,
    pub kind: DocKind,
    pub language: Option<String>,
    pub content_hash: String,
    #[serde(default = "first_revision")]
    pub revision: u32,
    pub char_len: usize,
    pub updated_at: i64,
    #[serde(flatten)]
    pub validity: crate::temporal::Validity,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DocumentRevision {
    pub document_id: String,
    pub revision: u32,
    pub content_hash: String,
    pub char_len: usize,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct SourceDoc {
    pub uri: String,
    pub title: String,
    pub kind: DocKind,
    pub language: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum IndexStatus {
    Building,
    Ready,
    Failed,
    Interrupted,
}

impl IndexStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Building => "building",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "ready" => Self::Ready,
            "failed" => Self::Failed,
            "interrupted" => Self::Interrupted,
            _ => Self::Building,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IndexInfo {
    pub id: String,
    pub collection_id: String,
    pub pipeline: String,
    pub chunker: String,
    pub chunker_hash: String,
    pub embedder: String,
    pub backend: String,
    pub dim: usize,
    pub status: IndexStatus,
    #[serde(default)]
    pub outdated: bool,
    pub chunk_count: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolKind {
    Item,
    Stub,
    Use,
}

impl SymbolKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Stub => "stub",
            Self::Use => "use",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "stub" => Self::Stub,
            "use" => Self::Use,
            _ => Self::Item,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    pub start: usize,
    pub head_end: usize,
    pub end: usize,
}

impl Symbol {
    pub fn declares_only(&self, (start, end): (usize, usize)) -> bool {
        self.kind != SymbolKind::Item || (start >= self.start && end <= self.head_end)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkDraft {
    pub start: usize,
    pub end: usize,
    pub heading_path: Vec<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Chunk {
    pub id: String,
    pub index_id: String,
    pub document_id: String,
    #[serde(default = "first_revision")]
    pub revision: u32,
    pub ordinal: i64,
    pub start: usize,
    pub end: usize,
    pub heading_path: Vec<String>,
    pub text: String,
    pub tokens: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Hit {
    #[serde(default)]
    pub pk: u64,
    pub chunk: Chunk,
    pub document_uri: String,
    pub document_title: String,
    pub dense_rank: Option<usize>,
    pub dense_score: Option<f32>,
    pub keyword_rank: Option<usize>,
    pub keyword_score: Option<f32>,
    pub fused_rank: usize,
    pub fused_score: f32,
    pub rerank_score: Option<f32>,
    pub rank: usize,
    pub in_context: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Supported,
    Partial,
    Unsupported,
}

impl Verdict {
    pub fn weight(self) -> f32 {
        match self {
            Self::Supported => 1.0,
            Self::Partial => 0.5,
            Self::Unsupported => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LlmPolicy::{self, AskEachTime, LocalOnly, NoLlm, RemoteAllowed};

    #[test]
    fn the_stricter_of_two_policies_wins_in_either_order() {
        let from_loose_to_strict = [RemoteAllowed, AskEachTime, LocalOnly, NoLlm];
        for (at, loose) in from_loose_to_strict.into_iter().enumerate() {
            assert_eq!(LlmPolicy::parse(loose.as_str()), loose);
            for strict in from_loose_to_strict.into_iter().skip(at) {
                assert_eq!(loose.strictest(strict), strict);
                assert_eq!(strict.strictest(loose), strict);
            }
        }
    }
}
