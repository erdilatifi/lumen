use std::sync::Arc;
use std::time::Duration;

use lumen_core::Error;
use lumen_core::types::LlmPolicy;
use lumen_verify::format::{Passage, PassageInput};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::time::timeout;

use super::error::ProxyError;
use super::evidence;
use crate::Engine;
use crate::answer::WEAK_EVIDENCE_MESSAGE;
use crate::intervene::{scrub, source_label};
use crate::retrieve::{MAX_QUERY_CHARS, RetrieveRequest};

pub const DEFAULT_MAX_PASSAGES: usize = 5;
pub const DEFAULT_BUDGET_TOKENS: usize = 1500;
pub const MAX_COLLECTIONS: usize = 8;
pub const COLLECTIONS_HEADER: &str = "x-lumen-collections";
pub const METADATA_KEY: &str = "lumen_collections";
pub const NOT_FOUND_REASON: &str = "not_found";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Retrieval {
    pub collections: Vec<String>,
    pub max_passages: usize,
    pub budget_tokens: usize,
}

impl Default for Retrieval {
    fn default() -> Self {
        Self {
            collections: Vec::new(),
            max_passages: DEFAULT_MAX_PASSAGES,
            budget_tokens: DEFAULT_BUDGET_TOKENS,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotFound {
    #[default]
    Pass,
    Answer,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Citation {
    pub id: String,
    pub collection: String,
    pub document_id: String,
    pub uri: String,
    pub title: String,
    pub revision: u32,
    pub start: usize,
    pub end: usize,
    pub score: f32,
}

#[derive(Debug, Default)]
pub struct Retrieved {
    pub passages: Vec<PassageInput>,
    pub citations: Vec<Citation>,
    pub collection_id: Option<String>,
    pub searched: Vec<String>,
    pub nothing: Option<String>,
    pub scrubbing: bool,
}

pub fn parse_collections(list: &str) -> Result<Vec<String>, ProxyError> {
    let mut names: Vec<String> = Vec::new();
    for name in list.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        if !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    if names.len() > MAX_COLLECTIONS {
        return Err(ProxyError::InvalidRequest(format!(
            "at most {MAX_COLLECTIONS} collections per request"
        )));
    }
    Ok(names)
}

pub fn requested(
    headers: &axum::http::HeaderMap,
    body: &mut Value,
) -> Result<Option<Vec<String>>, ProxyError> {
    let from_metadata = body
        .get_mut("metadata")
        .and_then(Value::as_object_mut)
        .and_then(|m| m.remove(METADATA_KEY));
    if body
        .get("metadata")
        .and_then(Value::as_object)
        .is_some_and(|m| m.is_empty())
        && let Some(object) = body.as_object_mut()
    {
        object.remove("metadata");
    }
    let from_header = headers
        .get(COLLECTIONS_HEADER)
        .map(|v| {
            v.to_str().map(str::to_string).map_err(|_| {
                ProxyError::InvalidRequest(format!("{COLLECTIONS_HEADER} is not text"))
            })
        })
        .transpose()?;
    let text = match (from_header, from_metadata) {
        (Some(header), _) => header,
        (None, Some(Value::String(text))) => text,
        (None, Some(Value::Array(items))) => items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(","),
        (None, Some(_)) => {
            return Err(ProxyError::InvalidRequest(format!(
                "metadata.{METADATA_KEY} must be a comma separated string"
            )));
        }
        (None, None) => return Ok(None),
    };
    if text.trim().eq_ignore_ascii_case("none") {
        return Ok(Some(Vec::new()));
    }
    parse_collections(&text).map(Some)
}

pub fn check_policy(
    name: &str,
    policy: LlmPolicy,
    upstream_is_local: bool,
) -> Result<(), ProxyError> {
    match policy {
        LlmPolicy::NoLlm => Err(ProxyError::CollectionPolicy(format!(
            "collection '{name}' has the policy no_llm and may not be sent to any model"
        ))),
        LlmPolicy::LocalOnly if !upstream_is_local => Err(ProxyError::CollectionPolicy(format!(
            "collection '{name}' is local_only and the upstream is not on this machine; allow it with `lumen ingest <path> --collection {name} --policy remote_allowed` or point --upstream at a local model"
        ))),
        _ => Ok(()),
    }
}

fn failed(e: Error) -> ProxyError {
    match e {
        Error::NotFound(m) => ProxyError::UnknownCollection(m),
        other => ProxyError::Retrieval(other.to_string()),
    }
}

pub async fn search(
    engine: &Arc<Engine>,
    config: &Retrieval,
    collections: &[String],
    query: &str,
    upstream_is_local: bool,
    deadline: Duration,
) -> Result<Retrieved, ProxyError> {
    let query: String = query.trim().chars().take(MAX_QUERY_CHARS).collect();
    let work = gather(engine, config, collections, &query, upstream_is_local);
    timeout(deadline, work).await.map_err(|_| {
        ProxyError::Retrieval(format!(
            "retrieval took longer than {} s",
            deadline.as_secs()
        ))
    })?
}

struct Found {
    collection: String,
    source: lumen_core::pack::Source,
}

async fn gather(
    engine: &Arc<Engine>,
    config: &Retrieval,
    collections: &[String],
    query: &str,
    upstream_is_local: bool,
) -> Result<Retrieved, ProxyError> {
    let mut found: Vec<Found> = Vec::new();
    let mut searched = Vec::new();
    let mut nothing: Option<String> = None;
    let mut ids = Vec::new();
    let scrubbing = engine
        .pipeline(None)
        .map_err(failed)?
        .generation
        .scrub_instructions;
    for name in collections {
        let collection = engine.collection(name).map_err(failed)?;
        check_policy(name, collection.llm_policy, upstream_is_local)?;
        let mut retrieval = engine
            .retrieve(&RetrieveRequest {
                collection: collection.id.clone(),
                query: query.to_string(),
                budget_tokens: Some(config.budget_tokens),
                ..RetrieveRequest::default()
            })
            .await
            .map_err(failed)?;
        if scrubbing {
            scrub(&mut retrieval.sources, &mut retrieval.chunks);
        }
        searched.push(name.clone());
        ids.push(collection.id.clone());
        let decision = engine
            .calibration_for(&collection.id)
            .before_generation(&retrieval.signals, !retrieval.sources.is_empty());
        if let Some(reason) = decision.reason {
            nothing.get_or_insert_with(|| reason.name().to_string());
            continue;
        }
        if let Some(term) = engine.unmentioned_term(&retrieval).await.map_err(failed)? {
            nothing.get_or_insert_with(|| format!("the documents do not mention {term}"));
            continue;
        }
        found.extend(
            retrieval
                .sources
                .into_iter()
                .filter(|source| !source.text.trim().is_empty())
                .map(|source| Found {
                    collection: name.clone(),
                    source,
                }),
        );
    }
    found.sort_by(|a, b| b.source.score.total_cmp(&a.source.score));
    let mut used = 0;
    let mut kept = Vec::new();
    for item in found {
        let tokens = item.source.tokens;
        if kept.len() >= config.max_passages
            || (!kept.is_empty() && used + tokens > config.budget_tokens)
        {
            break;
        }
        used += tokens;
        kept.push(item);
    }
    let mut passages = Vec::new();
    let mut citations = Vec::new();
    for (i, item) in kept.into_iter().enumerate() {
        let id = (i + 1).to_string();
        let document = engine
            .store
            .document(&item.source.document_id)
            .map_err(failed)?;
        let (uri, title) = document
            .map(|d| (d.uri, d.title))
            .unwrap_or_else(|| (item.source.document_id.clone(), String::new()));
        passages.push(PassageInput::Passage(Passage {
            id: format!("retrieved:{id}"),
            text: item.source.text.clone(),
            source: Some(item.source.document_id.clone()),
            revision: Some(item.source.revision.to_string()),
            offset: Some(item.source.start),
        }));
        citations.push(Citation {
            id,
            collection: item.collection,
            document_id: item.source.document_id,
            uri,
            title,
            revision: item.source.revision,
            start: item.source.start,
            end: item.source.end,
            score: item.source.score,
        });
    }
    let collection_id = match ids.as_slice() {
        [only] => Some(only.clone()),
        _ => None,
    };
    let nothing = passages
        .is_empty()
        .then(|| nothing.unwrap_or_else(|| "no_evidence".into()));
    Ok(Retrieved {
        passages,
        citations,
        collection_id,
        searched,
        nothing,
        scrubbing,
    })
}

pub fn question_of(messages: &[Value], split: Option<&str>) -> Option<String> {
    let last = messages
        .iter()
        .rev()
        .find(|m| m.get("role").and_then(Value::as_str) == Some("user"))?;
    let whole = evidence::text(last.get("content").unwrap_or(&Value::Null));
    let question = split.map(str::to_string).unwrap_or(whole);
    let question = question.trim();
    (!question.is_empty()).then(|| question.to_string())
}

pub fn not_found_message(nothing: &str) -> String {
    match nothing.strip_prefix("the documents do not mention ") {
        Some(term) => format!("The documents do not mention {term}."),
        None => WEAK_EVIDENCE_MESSAGE.to_string(),
    }
}

pub fn inject(body: &mut Value, retrieved: &Retrieved) {
    if retrieved.passages.is_empty() {
        return;
    }
    let mut block = String::from(
        "\n\nSources retrieved for this question; answer from them and cite each claim as [n]:\n<context>\n",
    );
    for (citation, passage) in retrieved.citations.iter().zip(&retrieved.passages) {
        let PassageInput::Passage(p) = passage else {
            continue;
        };
        let label = source_label(&citation.uri, &[], retrieved.scrubbing);
        block.push_str(&format!("[{}] {}\n{}\n\n", citation.id, label, p.text));
    }
    block.push_str("</context>");
    let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) else {
        return;
    };
    let Some(last) = messages
        .iter_mut()
        .rev()
        .find(|m| m.get("role").and_then(Value::as_str) == Some("user"))
    else {
        return;
    };
    match last.get_mut("content") {
        Some(Value::String(text)) => text.push_str(&block),
        Some(Value::Array(parts)) => {
            parts.push(json!({ "type": "text", "text": block.trim_start() }))
        }
        _ => last["content"] = Value::String(block.trim_start().to_string()),
    }
}

pub fn footer(citations: &[Citation]) -> String {
    if citations.is_empty() {
        return String::new();
    }
    let mut out = String::from("\n\n[lumen: sources]");
    for c in citations {
        out.push_str(&format!("\n[{}] {}", c.id, c.uri));
    }
    out
}
