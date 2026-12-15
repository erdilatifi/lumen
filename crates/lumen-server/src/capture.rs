use lumen_core::events::{ClaimCheck, ClaimStatus, StageTimings};
use lumen_core::now_ms;
use lumen_core::pack::Source;
use lumen_store::{ClaimDraft, ClaimEvidence, ClaimRecord, Sampling, TraceRecord};
use lumen_verify::claims::strip_citations;
use lumen_verify::format::PassageInput;
use lumen_verify::{Report, Request, SentenceReport};
use serde_json::{Map, Value, json};

const LEXICAL: &str = "lexical";

#[derive(Debug, Clone)]
pub struct Lineage {
    pub backend: String,
    pub models: Vec<(&'static str, String)>,
}

pub fn model_entry(role: &str, id: &str, sha256: Option<&str>) -> String {
    match sha256 {
        Some(hash) => format!("{role}:{id}@sha256:{hash}"),
        None => format!("{role}:{id}"),
    }
}

fn name<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default()
}

fn shipped_verdict(claim: &ClaimCheck) -> String {
    match claim.status {
        Some(ClaimStatus::Contradicted) => name(&ClaimStatus::Contradicted),
        _ => name(&claim.verdict),
    }
}

pub fn answer_claims(
    trace: &TraceRecord,
    backend: &str,
    model_id: &str,
    sampling: &Sampling,
) -> Vec<ClaimRecord> {
    let tier = if backend == LEXICAL { LEXICAL } else { "fast" };
    trace
        .claims
        .iter()
        .map(|c| {
            let draft = ClaimDraft {
                trace_id: trace.id.clone(),
                collection_id: trace.collection_id.clone(),
                sentence_index: c.sentence_index,
                claim_text: strip_citations(&c.sentence),
                evidence: c
                    .evidence
                    .iter()
                    .map(|e| {
                        ClaimEvidence::new(
                            &e.document_id,
                            Some(e.revision.to_string()),
                            e.start,
                            e.end,
                            &e.text,
                        )
                    })
                    .collect(),
                verdict: shipped_verdict(c),
                score: f64::from(c.score),
                scores: json!({ tier: c.score }),
                model_id: model_id.to_string(),
                backend: backend.to_string(),
                probability: f64::from(c.score),
                disagreement: false,
                created_at: trace.created_at,
            };
            ClaimRecord::new(draft, sampling)
        })
        .collect()
}

fn checked(sentence: &SentenceReport) -> bool {
    !sentence
        .reasons
        .iter()
        .any(|r| matches!(name(r).as_str(), "not_checkable" | "unsupported_language"))
}

fn source_of(position: usize, passage: &PassageInput) -> Source {
    let (tag, source, offset, text) = match passage {
        PassageInput::Text(text) => (format!("p{}", position + 1), None, None, text),
        PassageInput::Passage(p) => (p.id.clone(), p.source.clone(), p.offset, &p.text),
    };
    let start = offset.unwrap_or(0);
    Source {
        document_id: source.unwrap_or_else(|| tag.clone()),
        tag,
        revision: 1,
        chunk_ids: Vec::new(),
        start,
        end: start.saturating_add(text.chars().count()),
        text: text.clone(),
        tokens: 0,
        score: 0.0,
    }
}

pub fn verify_trace(
    id: String,
    request: &Request,
    report: &Report,
    sampling: &Sampling,
) -> (TraceRecord, Vec<ClaimRecord>) {
    let trace = TraceRecord {
        id,
        collection_id: None,
        index_id: None,
        kind: "verify".into(),
        origin: "api".into(),
        query: request.question.clone().unwrap_or_default(),
        answer: Some(request.answer.clone()),
        abstained: false,
        confidence: None,
        coverage: None,
        top_score: None,
        generator: None,
        timings: StageTimings::default(),
        hits: Vec::new(),
        sources: request
            .passages
            .iter()
            .enumerate()
            .map(|(i, p)| source_of(i, p))
            .collect(),
        claims: Vec::new(),
        abstain: None,
        status: None,
        shown_answer: Some(report.verified_text.clone()),
        created_at: now_ms(),
    };
    let claims = report
        .sentences
        .iter()
        .filter(|s| checked(s))
        .map(|s| {
            let first = &report.verifier.backend;
            let backend = s.backend.as_ref().unwrap_or(first);
            let escalation = report
                .verifier
                .escalation
                .as_ref()
                .filter(|e| e.backend == *backend && backend != first);
            let (tier, sha256) = match escalation {
                Some(e) => ("accurate", e.backend_sha256.as_deref()),
                None if backend == LEXICAL => (LEXICAL, None),
                None => ("fast", report.verifier.backend_sha256.as_deref()),
            };
            let mut scores = Map::new();
            scores.insert(tier.into(), json!(s.score));
            if let Some(p) = s.probability {
                scores.insert("combiner".into(), json!(p));
            }
            if let Some(signals) = &s.signals {
                scores.insert("signals".into(), json!(signals));
            }
            let draft = ClaimDraft {
                trace_id: trace.id.clone(),
                collection_id: None,
                sentence_index: s.index,
                claim_text: strip_citations(&s.text),
                evidence: s
                    .evidence
                    .iter()
                    .map(|e| {
                        ClaimEvidence::new(
                            e.source.as_ref().unwrap_or(&e.passage),
                            e.revision.clone(),
                            e.source_start.unwrap_or(e.start),
                            e.source_end.unwrap_or(e.end),
                            &e.quote,
                        )
                    })
                    .collect(),
                verdict: name(&s.verdict),
                score: s.score,
                scores: Value::Object(scores),
                model_id: model_entry("verifier", backend, sha256),
                backend: backend.clone(),
                probability: s.probability.unwrap_or(s.score),
                disagreement: false,
                created_at: trace.created_at,
            };
            ClaimRecord::new(draft, sampling)
        })
        .collect();
    (trace, claims)
}
