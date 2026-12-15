use std::sync::Arc;

use lumen_core::events::{ClaimCheck, ClaimStatus, StageTimings};
use lumen_core::now_ms;
use lumen_core::pack::Source;
use lumen_store::{ClaimDraft, ClaimEvidence, ClaimRecord, Sampling, Store, TraceRecord, new_id};
use lumen_verify::claims::strip_citations;
use lumen_verify::format::{PassageInput, TIER_FAST, TIER_LEXICAL};
use lumen_verify::{Escalated, Report, Request, SentenceReport};
use serde_json::{Map, Value, json};
use tokio::task::JoinHandle;

#[derive(Debug, Clone)]
pub struct Lineage {
    pub backend: String,
    pub models: Vec<(&'static str, String)>,
}

#[derive(Clone)]
pub struct Capture {
    pub store: Arc<Store>,
    pub sampling: Sampling,
}

impl Capture {
    pub fn record(
        &self,
        origin: &str,
        request: &Request,
        report: &Report,
        escalated: &[Escalated],
    ) -> JoinHandle<()> {
        let (trace, claims) =
            verify_trace(new_id(), origin, request, report, escalated, &self.sampling);
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(e) = store.insert_trace_with_claims(&trace, &claims) {
                tracing::warn!(error = %e, "failed to write trace");
            }
        })
    }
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
    let tier = if backend == TIER_LEXICAL {
        TIER_LEXICAL
    } else {
        TIER_FAST
    };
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
                scores: json!({
                    tier: { "verdict": c.verdict, "score": c.score },
                    "answered": { "tier": tier, "model": backend },
                }),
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
    origin: &str,
    request: &Request,
    report: &Report,
    escalated: &[Escalated],
    sampling: &Sampling,
) -> (TraceRecord, Vec<ClaimRecord>) {
    let trace = TraceRecord {
        id,
        collection_id: None,
        index_id: None,
        kind: "verify".into(),
        origin: origin.into(),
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
            let tier = report.verifier.tier_of(s.backend.as_deref());
            let tiers = escalated.iter().find(|t| t.sentence == s.index);
            let mut scores = Map::new();
            let mut model_id =
                model_entry("verifier", first, report.verifier.backend_sha256.as_deref());
            match tiers {
                Some(t) => {
                    scores.insert(
                        TIER_FAST.into(),
                        json!({ "verdict": t.fast.verdict, "score": t.fast.score }),
                    );
                    scores.insert(
                        lumen_verify::format::TIER_ACCURATE.into(),
                        json!({ "verdict": t.accurate.verdict, "score": t.accurate.score }),
                    );
                    if let Some(e) = &report.verifier.escalation {
                        model_id.push(';');
                        model_id.push_str(&model_entry(
                            "verifier",
                            &e.backend,
                            e.backend_sha256.as_deref(),
                        ));
                    }
                }
                None => {
                    scores.insert(
                        tier.into(),
                        json!({ "verdict": s.verdict, "score": s.score }),
                    );
                }
            }
            scores.insert("answered".into(), json!({ "tier": tier, "model": backend }));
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
                model_id,
                backend: backend.clone(),
                probability: s.probability.unwrap_or(s.score),
                disagreement: tiers.is_some_and(|t| t.fast.verdict != t.accurate.verdict),
                created_at: trace.created_at,
            };
            ClaimRecord::new(draft, sampling)
        })
        .collect();
    (trace, claims)
}

#[cfg(test)]
mod tests {
    use lumen_core::traits::Verifier;
    use lumen_verify::{Checker, Escalation, Lazy, Limits};

    use super::*;

    struct Fixed(&'static str, f32);

    impl Verifier for Fixed {
        fn id(&self) -> &str {
            self.0
        }

        fn entailment(&self, _claim: &str, premises: &[String]) -> lumen_core::Result<Vec<f32>> {
            Ok(vec![self.1; premises.len()])
        }
    }

    #[test]
    fn an_escalated_claim_records_both_tiers_and_their_disagreement() {
        let checker = Checker {
            escalation: Some(Escalation {
                verifier: Arc::new(Lazy::new("large", || {
                    Ok((
                        Arc::new(Fixed("large", 0.99)) as Arc<dyn Verifier>,
                        Some("abc".into()),
                    ))
                })),
                low: 0.3,
                high: 0.9,
            }),
            ..Checker::new(Arc::new(Fixed("small", 0.5)), None)
        };
        let request: Request = serde_json::from_value(json!({
            "format": lumen_verify::FORMAT,
            "answer": "The cache keeps its entries on the local disk.",
            "passages": ["Entries are written to disk by the cache layer."],
            "options": { "assurance": "high" }
        }))
        .unwrap();
        let outcome = checker.check(&request, &Limits::default()).unwrap();
        let sampling = Sampling::default();
        let (_, claims) = verify_trace(
            "t".into(),
            "api",
            &request,
            &outcome.report,
            &outcome.escalated,
            &sampling,
        );
        let [claim] = claims.as_slice() else {
            panic!("expected one claim");
        };
        assert!((claim.scores["fast"]["score"].as_f64().unwrap() - 0.5).abs() < 1e-4);
        assert!((claim.scores["accurate"]["score"].as_f64().unwrap() - 0.99).abs() < 1e-4);
        assert_ne!(
            claim.scores["fast"]["verdict"],
            claim.scores["accurate"]["verdict"]
        );
        assert_eq!(claim.scores["priority"]["disagreement"], true);
        assert!(claim.active_p >= sampling.beta);
        assert_eq!(claim.model_id, "verifier:small;verifier:large@sha256:abc");
        assert_eq!(claim.scores["answered"]["tier"], "accurate");
        assert_eq!(claim.scores["answered"]["model"], "large");
    }

    #[test]
    fn a_claim_the_fast_tier_answered_is_labelled_fast_and_carries_the_model_hash() {
        let checker = Checker {
            escalation: Some(Escalation {
                verifier: Arc::new(Lazy::new("large", || {
                    Ok((
                        Arc::new(Fixed("large", 0.99)) as Arc<dyn Verifier>,
                        Some("abc".into()),
                    ))
                })),
                low: 0.3,
                high: 0.9,
            }),
            ..Checker::new(Arc::new(Fixed("small", 0.95)), Some("def".into()))
        };
        let request: Request = serde_json::from_value(json!({
            "format": lumen_verify::FORMAT,
            "answer": "The cache keeps its entries on the local disk.",
            "passages": ["Entries are written to disk by the cache layer."],
            "options": { "assurance": "high" }
        }))
        .unwrap();
        let outcome = checker.check(&request, &Limits::default()).unwrap();
        assert_eq!(
            outcome.report.verifier.backend_sha256.as_deref(),
            Some("def")
        );
        let (_, claims) = verify_trace(
            "t".into(),
            "api",
            &request,
            &outcome.report,
            &outcome.escalated,
            &Sampling::default(),
        );
        let [claim] = claims.as_slice() else {
            panic!("expected one claim");
        };
        assert_eq!(claim.scores["answered"]["tier"], "fast");
        assert_eq!(claim.scores["answered"]["model"], "small");
        assert!(claim.scores.get("accurate").is_none());
        assert_eq!(claim.model_id, "verifier:small@sha256:def");
    }
}
