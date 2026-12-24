use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;

use lumen_core::events::{CheckedClaim, ClaimCheck, ClaimStatus, Remembered, StageTimings};
use lumen_core::now_ms;
use lumen_core::pack::Source;
use lumen_core::types::Verdict;
use lumen_stats::memory::Effect;
use lumen_store::{
    ClaimDraft, ClaimEvidence, ClaimRecord, MemoryHit, Sampling, Store, TraceRecord, claim_hash,
    evidence_hash, new_id, remember,
};
use lumen_verify::claims::{strip_citations, thresholds};
use lumen_verify::format::PassageInput;
use lumen_verify::{Escalated, Report, Request, SentenceReport};
use serde_json::{Map, Value, json};
use tokio::task::JoinHandle;

const LEXICAL: &str = "lexical";
const BETWEEN_BATCHES: Duration = Duration::from_millis(200);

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
        self.record_as(origin, None, request, report, escalated)
    }

    pub fn record_as(
        &self,
        origin: &str,
        asker: Option<String>,
        request: &Request,
        report: &Report,
        escalated: &[Escalated],
    ) -> JoinHandle<()> {
        self.record_traced(new_id(), None, origin, asker, request, report, escalated)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_traced(
        &self,
        trace_id: String,
        collection_id: Option<String>,
        origin: &str,
        asker: Option<String>,
        request: &Request,
        report: &Report,
        escalated: &[Escalated],
    ) -> JoinHandle<()> {
        let (mut trace, mut claims) =
            verify_trace(trace_id, origin, request, report, escalated, &self.sampling);
        trace.collection_id.clone_from(&collection_id);
        for claim in &mut claims {
            claim.collection_id.clone_from(&collection_id);
            claim.asker.clone_from(&asker);
        }
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(e) = store.mark_memory(&mut claims) {
                tracing::warn!(error = %e, "claim memory lookup failed");
            }
            if let Err(e) = store.insert_trace_with_claims(&trace, &claims) {
                tracing::warn!(error = %e, "failed to write trace");
            }
        })
    }
}

pub fn link_older_answers(store: Arc<Store>) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let store = store.clone();
            let linked = tokio::task::spawn_blocking(move || store.link_older_answers()).await;
            match linked {
                Ok(Ok(ControlFlow::Continue(()))) => tokio::time::sleep(BETWEEN_BATCHES).await,
                Ok(Ok(ControlFlow::Break(()))) => return,
                Ok(Err(error)) => {
                    tracing::warn!(%error, "older answers are linked again at the next start");
                    return;
                }
                Err(_) => return,
            }
        }
    })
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

fn shipped_verdict(claim: &ClaimCheck, memory: Option<&Remembered>) -> String {
    let (verdict, status) = checker_of(claim, memory);
    match status {
        Some(ClaimStatus::Contradicted) => name(&ClaimStatus::Contradicted),
        _ => name(&verdict),
    }
}

fn checker_of(claim: &ClaimCheck, memory: Option<&Remembered>) -> (Verdict, Option<ClaimStatus>) {
    match memory {
        Some(m) => (m.checker, m.checker_status),
        None => (claim.verdict, claim.status),
    }
}

fn evidence_of(claim: &ClaimCheck) -> Vec<ClaimEvidence> {
    claim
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
        .collect()
}

pub fn recall(store: &Store, collection: Option<&str>, claim: &ClaimCheck) -> Option<MemoryHit> {
    let found = store.memory_lookup(
        &claim_hash(&strip_citations(&claim.sentence)),
        &evidence_hash(&evidence_of(claim)),
        collection,
        shipped_verdict(claim, None) == "supported",
    );
    match found {
        Ok(hit) => hit,
        Err(e) => {
            tracing::warn!(error = %e, "claim memory lookup failed");
            None
        }
    }
}

pub fn serve_memory(mut claim: ClaimCheck, hit: Option<&MemoryHit>) -> CheckedClaim {
    let Some(hit) = hit.filter(|h| h.applies && h.effect != Effect::Confirms) else {
        return CheckedClaim {
            claim,
            memory: None,
        };
    };
    let guarded = matches!(
        claim.status,
        Some(ClaimStatus::Contradicted | ClaimStatus::Stale)
    );
    if hit.supported && guarded {
        return CheckedClaim {
            claim,
            memory: None,
        };
    }
    let memory = Some(Remembered {
        claim_id: hit.claim_id.clone(),
        supported: hit.supported,
        verified_at: hit.verified_at,
        checker: claim.verdict,
        checker_status: claim.status,
    });
    if hit.supported {
        claim.verdict = Verdict::Supported;
        claim.status = None;
    } else {
        claim.verdict = Verdict::Unsupported;
        claim.status = Some(ClaimStatus::Unsupported);
    }
    CheckedClaim { claim, memory }
}

fn served_hit(m: &Remembered) -> MemoryHit {
    MemoryHit {
        claim_id: m.claim_id.clone(),
        supported: m.supported,
        effect: if m.supported {
            Effect::Loosens
        } else {
            Effect::Tightens
        },
        verified_at: m.verified_at,
        applies: true,
    }
}

fn cut(backend: &str) -> f64 {
    f64::from(thresholds(backend, None).supported)
}

pub fn answer_claims(
    trace: &TraceRecord,
    backend: &str,
    model_id: &str,
    sampling: &Sampling,
    remembered: &BTreeMap<usize, Remembered>,
) -> Vec<ClaimRecord> {
    let tier = if backend == LEXICAL { LEXICAL } else { "fast" };
    trace
        .claims
        .iter()
        .map(|c| {
            let memory = remembered.get(&c.sentence_index);
            let draft = ClaimDraft {
                trace_id: trace.id.clone(),
                collection_id: trace.collection_id.clone(),
                sentence_index: c.sentence_index,
                claim_text: strip_citations(&c.sentence),
                evidence: evidence_of(c),
                verdict: shipped_verdict(c, memory),
                score: f64::from(c.score),
                scores: json!({ tier: { "verdict": checker_of(c, memory).0, "score": c.score, "cut": cut(backend) } }),
                model_id: model_id.to_string(),
                backend: backend.to_string(),
                probability: f64::from(c.score),
                disagreement: false,
                created_at: trace.created_at,
            };
            let mut record = ClaimRecord::new(draft, sampling);
            if let Some(m) = memory {
                remember(&mut record, &served_hit(m), true);
            }
            record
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
        repairs: Vec::new(),
        abstain: None,
        status: None,
        shown_answer: Some(report.verified_text.clone()),
        completeness_note: None,
        created_at: now_ms(),
    };
    let claims = report
        .sentences
        .iter()
        .filter(|s| checked(s))
        .map(|s| {
            let first = &report.verifier.backend;
            let backend = s.backend.as_ref().unwrap_or(first);
            let tiers = escalated.iter().find(|t| t.sentence == s.index);
            let mut scores = Map::new();
            let mut model_id =
                model_entry("verifier", first, report.verifier.backend_sha256.as_deref());
            match tiers {
                Some(t) => {
                    let accurate = report
                        .verifier
                        .escalation
                        .as_ref()
                        .map_or(first.as_str(), |e| e.backend.as_str());
                    scores.insert(
                        "fast".into(),
                        json!({ "verdict": t.fast.verdict, "score": t.fast.score, "cut": cut(first) }),
                    );
                    scores.insert(
                        "accurate".into(),
                        json!({ "verdict": t.accurate.verdict, "score": t.accurate.score, "cut": cut(accurate) }),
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
                    let tier = if backend == LEXICAL { LEXICAL } else { "fast" };
                    scores.insert(
                        tier.into(),
                        json!({ "verdict": s.verdict, "score": s.score, "cut": cut(backend) }),
                    );
                }
            }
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
    }
}
