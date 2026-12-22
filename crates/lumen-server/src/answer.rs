use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use futures::StreamExt;
use lumen_core::abstain::{AbstainReason, Signals};
use lumen_core::events::{
    AnswerStatus, ClaimCheck, Completeness, CompletenessStatus, Outcome, QueryEvent, ReaderOutcome,
    Remembered, RepairOutcome, RepairRecord, SlotCheck, SupportStatus, settle,
};
use lumen_core::question::analyze;
use lumen_core::types::{LlmPolicy, Verdict};
use lumen_core::{Error, now_ms};
use lumen_llm::{ChatRequest, Message, TokenStream};
use lumen_store::{TraceRecord, new_id};
use lumen_verify::repair::released_text;
use serde::Deserialize;
use tokio::sync::mpsc;
use utoipa::ToSchema;

use crate::capture::{Lineage, answer_claims};
use crate::engine::Engine;
use crate::intervene::{EvidenceEdits, scrub, suspect_tags};
use crate::plan::{answer_checks, completeness, evidence_checks, support};
use crate::repair::{Repairing, Rewriter, SentenceChecker};
use crate::rerank::Observe;
use crate::retrieve::{Retrieval, RetrieveRequest};
use crate::verify::{answer_sentences, citations, coverage, dropped, extractive_answer, judged};

type TimedRead = Option<(Option<ReaderOutcome>, f64)>;
type VerifyModels = (
    Arc<dyn lumen_core::traits::Verifier>,
    Option<(Arc<dyn lumen_core::traits::Reranker>, f32)>,
);

pub use crate::verify::REFUSAL;

#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
pub struct AnswerRequest {
    #[serde(flatten)]
    pub retrieve: RetrieveRequest,
    #[serde(default)]
    pub verify: Option<bool>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub stream: Option<bool>,
    #[serde(default)]
    pub slots: Option<bool>,
    #[serde(default)]
    pub reader: Option<bool>,
    #[serde(default)]
    pub complete: Option<bool>,
    #[serde(default)]
    pub staged: Option<bool>,
    #[serde(default)]
    pub relevance: Option<bool>,
    #[serde(default)]
    pub partial: Option<bool>,
    #[serde(default)]
    pub evidence: Option<EvidenceEdits>,
    #[serde(default)]
    pub scrub: Option<bool>,
}

struct Finished {
    exposures: Vec<lumen_store::Exposure>,
    answer: String,
    verified_answer: Option<String>,
    status: AnswerStatus,
    error: Option<String>,
    abstain_message: Option<String>,
    confidence: f32,
    coverage: Option<f32>,
    relevance: Option<f32>,
    generator: String,
    support: Option<SupportStatus>,
    completeness: Option<Completeness>,
    reader: Option<ReaderOutcome>,
    dropped: Vec<usize>,
    lineage: Option<Lineage>,
    asker: Option<String>,
    remembered: BTreeMap<usize, Remembered>,
}

fn missing_slot(completeness: &Completeness, complete: bool) -> Option<&SlotCheck> {
    match (complete, completeness.status) {
        (true, CompletenessStatus::Missing) => completeness.slots.first(),
        (false, _) => completeness.slots.iter().find(|s| !s.in_answer),
        _ => None,
    }
}

fn supplied(completeness: &Completeness, repairs: &[RepairRecord]) -> Completeness {
    let accepted: Vec<ClaimCheck> = repairs
        .iter()
        .filter(|r| r.outcome == RepairOutcome::Repaired)
        .flat_map(|r| &r.attempts)
        .filter(|a| a.rejected.is_none())
        .flat_map(|a| a.checks.clone())
        .collect();
    let mut slots = completeness.slots.clone();
    answer_checks(&mut slots, &accepted, None);
    for (slot, original) in slots.iter_mut().zip(&completeness.slots) {
        slot.in_answer |= original.in_answer;
    }
    Completeness {
        status: completeness.status,
        slots,
    }
}

fn partial_note(answer: &str, completeness: &Completeness) -> Option<String> {
    let gaps: Vec<String> = completeness
        .slots
        .iter()
        .filter(|s| !s.in_answer)
        .map(|s| format!("No source gives {}.", s.slot.describe()))
        .collect();
    (!gaps.is_empty()).then(|| format!("{} {}", answer.trim_end(), gaps.join(" ")))
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn build_prompt(system: &str, retrieval: &Retrieval) -> Vec<Message> {
    let mut context = String::from("<sources>\n");
    for s in &retrieval.sources {
        let hit = retrieval
            .hits
            .iter()
            .find(|h| s.chunk_ids.contains(&h.chunk.id));
        let label = hit
            .map(|h| {
                let mut l = h.document_uri.clone();
                if !h.chunk.heading_path.is_empty() {
                    l.push_str(" > ");
                    l.push_str(&h.chunk.heading_path.join(" > "));
                }
                l
            })
            .unwrap_or_default();
        context.push_str(&format!("[{}] ({})\n{}\n\n", s.tag, label, s.text));
    }
    context.push_str("</sources>\n\n");
    context.push_str(&format!("Question: {}", retrieval.query));
    vec![Message::system(system), Message::user(context)]
}

fn word_stream(text: String) -> TokenStream {
    let words: Vec<String> = text.split_inclusive(' ').map(String::from).collect();
    futures::stream::iter(words.into_iter().map(Ok)).boxed()
}

pub const WEAK_EVIDENCE_MESSAGE: &str =
    "The retrieved evidence is too weak to answer this question.";

impl Engine {
    pub fn answer(
        self: &Arc<Self>,
        req: AnswerRequest,
        origin: &str,
    ) -> mpsc::Receiver<QueryEvent> {
        self.answer_as(req, origin, None)
    }

    pub fn answer_as(
        self: &Arc<Self>,
        req: AnswerRequest,
        origin: &str,
        asker: Option<String>,
    ) -> mpsc::Receiver<QueryEvent> {
        let (tx, rx) = mpsc::channel(256);
        let engine = self.clone();
        let origin = origin.to_string();
        tokio::spawn(async move {
            engine
                .metrics
                .in_flight
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if let Err(e) = engine.run_answer(req, &origin, asker, &tx).await {
                let _ = tx
                    .send(QueryEvent::Error {
                        message: e.to_string(),
                    })
                    .await;
            }
            engine
                .metrics
                .in_flight
                .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        });
        rx
    }

    async fn run_answer(
        self: &Arc<Self>,
        req: AnswerRequest,
        origin: &str,
        asker: Option<String>,
        tx: &mpsc::Sender<QueryEvent>,
    ) -> lumen_core::Result<()> {
        let started = Instant::now();
        let trace_id = new_id();
        let pipeline = self.effective_pipeline(&req.retrieve)?;
        let observe = req.evidence.is_none().then(|| Observe {
            seed: trace_id.clone(),
            explore: self.config.consolidation.explore,
        });
        let mut retrieval = self
            .retrieve_observed(&req.retrieve, observe.as_ref())
            .await?;
        if let Some(edits) = &req.evidence {
            self.intervene(&mut retrieval, edits)?;
        }
        let mut suspect = suspect_tags(&retrieval.sources);
        let scrubbing = req.scrub.unwrap_or(pipeline.generation.scrub_instructions);
        if scrubbing {
            scrub(&mut retrieval.sources, &mut retrieval.chunks);
        }
        let verify = req.verify.unwrap_or(pipeline.verify.enabled);
        let slots = verify && req.slots.unwrap_or(pipeline.verify.slots);
        let complete = verify && req.complete.unwrap_or(pipeline.verify.complete);
        let staged = req.staged.unwrap_or(pipeline.verify.staged);
        let glossary = self.config.glossary.clone();
        let relevance_min = pipeline
            .verify
            .relevance_min
            .filter(|_| req.relevance != Some(false));
        let symbols = pipeline.retrieval.symbols;
        let reader_id = match req.reader {
            Some(true) => Some(
                pipeline
                    .verify
                    .reader
                    .clone()
                    .unwrap_or_else(|| lumen_models::DEFAULT_READER.to_string()),
            ),
            Some(false) => None,
            None => pipeline.verify.reader.clone(),
        };
        let question = analyze(&retrieval.query);
        let mut slot_checks = if verify {
            evidence_checks(&question, &retrieval.sources)
        } else {
            Vec::new()
        };
        let planned = Instant::now();
        if complete {
            let screened = retrieval.sources.len();
            self.plan_evidence(&req.retrieve, &mut retrieval, &mut slot_checks)
                .await;
            let planned = &mut retrieval.sources[screened..];
            suspect.extend(suspect_tags(planned));
            if scrubbing && scrub(planned, &mut retrieval.chunks) > 0 {
                for check in &mut slot_checks {
                    check.in_evidence = retrieval
                        .sources
                        .iter()
                        .any(|s| check.slot.found_in(&s.text));
                }
            }
        }
        let mut timings = retrieval.timings.clone();
        if complete {
            timings.plan_ms = ms(planned);
        }
        let _ = tx
            .send(QueryEvent::Retrieval {
                trace_id: trace_id.clone(),
                query: retrieval.query.clone(),
                index_id: retrieval.index.id.clone(),
                hits: retrieval.hits.clone(),
                sources: retrieval.sources.clone(),
                signals: retrieval.signals,
                timings: timings.clone(),
                question: Some(question),
                suspect,
            })
            .await;

        let calibration = self.calibration_for(&retrieval.collection.id);
        let pre = calibration.before_generation(&retrieval.signals, !retrieval.sources.is_empty());
        let mut trace = TraceRecord {
            id: trace_id.clone(),
            collection_id: Some(retrieval.collection.id.clone()),
            index_id: Some(retrieval.index.id.clone()),
            kind: "answer".into(),
            origin: origin.into(),
            query: retrieval.query.clone(),
            answer: None,
            abstained: false,
            confidence: Some(pre.confidence),
            coverage: None,
            top_score: Some(retrieval.signals.top_score),
            generator: None,
            timings: timings.clone(),
            hits: retrieval.hits.clone(),
            sources: retrieval.sources.clone(),
            claims: vec![],
            repairs: Vec::new(),
            abstain: None,
            status: None,
            shown_answer: None,
            completeness_note: None,
            created_at: now_ms(),
        };
        let unmentioned = match pre.reason {
            Some(_) => None,
            None => self.unmentioned_term(&retrieval).await?,
        };
        let early = pre
            .reason
            .map(|r| (r, WEAK_EVIDENCE_MESSAGE.to_string()))
            .or_else(|| {
                unmentioned.map(|term| {
                    (
                        AbstainReason::UnmentionedTerm,
                        format!("The documents do not mention {term}."),
                    )
                })
            });
        if let Some((reason, message)) = early {
            let _ = tx
                .send(QueryEvent::Abstain {
                    reason,
                    confidence: pre.confidence,
                    message: message.clone(),
                })
                .await;
            timings.total_ms = ms(started);
            self.admission.record(&timings);
            trace.abstained = true;
            trace.timings = timings.clone();
            trace.abstain = Some(
                serde_json::json!({ "reason": reason, "stage": "retrieval", "message": message }),
            );
            self.finish(
                tx,
                trace,
                Finished {
                    exposures: std::mem::take(&mut retrieval.exposures),
                    answer: String::new(),
                    verified_answer: None,
                    status: AnswerStatus::Abstained,
                    error: None,
                    abstain_message: Some(message),
                    confidence: pre.confidence,
                    coverage: None,
                    relevance: None,
                    generator: "none".into(),
                    support: None,
                    completeness: None,
                    reader: None,
                    dropped: Vec::new(),
                    lineage: None,
                    asker,
                    remembered: BTreeMap::new(),
                },
            )
            .await;
            return Ok(());
        }

        let policy = retrieval.collection.llm_policy;
        let provider = req
            .provider
            .clone()
            .unwrap_or_else(|| pipeline.generation.provider.clone());
        let request = ChatRequest {
            messages: build_prompt(&self.config.prompt(&pipeline.generation.prompt), &retrieval),
            model: pipeline.generation.model.clone(),
            max_tokens: pipeline.generation.max_tokens,
            temperature: pipeline.generation.temperature,
        };
        let generation_started = Instant::now();
        let (mut tokens, generator, served) =
            match self.llm.stream(&provider, policy, request.clone()).await {
                Ok(g) => {
                    let label = g.label();
                    (g.tokens, label, Some(g.provider))
                }
                Err(e) => {
                    tracing::warn!(%provider, error = %e, "generation fell back to extractive");
                    let reason = match e {
                        Error::Policy(_) if !self.llm.generation_allowed(policy) => "no_llm",
                        Error::Policy(_) => "llm_policy",
                        _ => "provider unavailable",
                    };
                    self.metrics
                        .inc("generation_fallback_total", &format!("reason=\"{reason}\""));
                    (
                        word_stream(extractive_answer(&retrieval.query, &retrieval.sources)),
                        format!("extractive ({reason})"),
                        None,
                    )
                }
            };

        let mut models = vec![("embedder", retrieval.index.embedder.clone())];
        if pipeline.rerank.enabled {
            models.push(("reranker", pipeline.rerank.model.clone()));
        }
        if let Some(id) = &reader_id {
            models.push(("reader", id.to_string()));
        }
        if verify && relevance_min.is_some() {
            models.push(("judge", pipeline.relevance_model().to_string()));
        }
        let reader_task = reader_id.map(|id| {
            let engine = self.clone();
            let (query, sources) = (retrieval.query.clone(), retrieval.sources.clone());
            tokio::spawn(async move {
                let t = Instant::now();
                let read = engine.read_evidence(&id, &query, &sources).await;
                (read, ms(t))
            })
        });
        let read: Arc<Mutex<TimedRead>> = Arc::default();
        let verify_model = if verify {
            Some(self.served_verifier(&pipeline.verify.model).await)
        } else {
            None
        };
        let judge_model = relevance_min
            .filter(|_| verify)
            .map(|min| (pipeline.relevance_model().to_string(), min));
        let claims: Arc<Mutex<Vec<ClaimCheck>>> = Arc::default();
        let remembered: Arc<Mutex<BTreeMap<usize, Remembered>>> = Arc::default();
        let relevance: Arc<Mutex<Option<f32>>> = Arc::default();
        let verify_ms: Arc<Mutex<(f64, f64)>> = Arc::default();
        let verify_failed: Arc<Mutex<Option<String>>> = Arc::default();
        let used_verifier: Arc<Mutex<Option<String>>> = Arc::default();
        let (vtx, mut vrx) = mpsc::unbounded_channel::<(usize, String, (usize, usize))>();
        let verify_task = {
            let tx = tx.clone();
            let claims = claims.clone();
            let remembered = remembered.clone();
            let relevance = relevance.clone();
            let verify_ms = verify_ms.clone();
            let verify_failed = verify_failed.clone();
            let used_verifier = used_verifier.clone();
            let read = read.clone();
            let question = Arc::new(retrieval.query.clone());
            let sources = Arc::new(retrieval.sources.clone());
            let chunks = Arc::new(retrieval.chunks.clone());
            let stale = Arc::new(retrieval.stale.clone());
            let store = self.store.clone();
            let engine = self.clone();
            let collection = retrieval.collection.id.clone();
            let remembers = self.config.consolidation.serve_memory;
            tokio::spawn(async move {
                let models = engine
                    .verify_models(verify_model, judge_model, policy)
                    .await;
                let outcome = match reader_task {
                    Some(task) => task.await.ok(),
                    None => None,
                };
                let found = outcome.as_ref().and_then(|(r, _)| r.clone());
                *read.lock().unwrap_or_else(|e| e.into_inner()) = outcome;
                let (verifier, judge) = match models {
                    Ok(Some(models)) => models,
                    Ok(None) => {
                        while vrx.recv().await.is_some() {}
                        return None;
                    }
                    Err(e) => {
                        let message = e.to_string();
                        *verify_failed.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(message.clone());
                        let _ = tx.send(QueryEvent::Error { message }).await;
                        while vrx.recv().await.is_some() {}
                        return None;
                    }
                };
                *used_verifier.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(verifier.id().to_string());
                {
                    let (engine, id) = (engine.clone(), verifier.id().to_string());
                    tokio::spawn(async move { engine.model_hash(&id).await });
                }
                let checker = SentenceChecker {
                    verifier,
                    judge,
                    sources,
                    chunks,
                    stale,
                    question,
                    glossary,
                    store,
                    collection,
                    staged,
                    symbols,
                    remembers,
                };
                while let Some((index, sentence, offsets)) = vrx.recv().await {
                    let t = Instant::now();
                    let settled = {
                        let best = relevance.lock().unwrap_or_else(|e| e.into_inner());
                        checker
                            .judge
                            .as_ref()
                            .is_some_and(|(_, min)| best.is_some_and(|b| b >= *min))
                    };
                    let (c, found) = (checker.clone(), found.clone());
                    let spawned = Instant::now();
                    let task = tokio::task::spawn_blocking(move || {
                        let waited = ms(spawned);
                        lumen_models::take_lock_wait_ms();
                        let checked = c.check(index, &sentence, offsets, !settled, found.as_ref());
                        (checked, waited + lumen_models::take_lock_wait_ms())
                    })
                    .await;
                    let outcome = match task {
                        Ok((Ok(checked), queue_ms)) => Ok((checked, queue_ms)),
                        Ok((Err(e), _)) => Err(e.to_string()),
                        Err(e) => Err(e.to_string()),
                    };
                    let ((result, score), queue_ms) = match outcome {
                        Ok(done) => done,
                        Err(e) => {
                            let message = format!("the checker failed: {e}");
                            tracing::warn!(error = %e, "the checker failed");
                            *verify_failed.lock().unwrap_or_else(|e| e.into_inner()) =
                                Some(message.clone());
                            let _ = tx.send(QueryEvent::Error { message }).await;
                            while vrx.recv().await.is_some() {}
                            return None;
                        }
                    };
                    {
                        let mut spent = verify_ms.lock().unwrap_or_else(|e| e.into_inner());
                        spent.0 += ms(t);
                        spent.1 += queue_ms;
                    }
                    if let Some(score) = score {
                        let mut best = relevance.lock().unwrap_or_else(|e| e.into_inner());
                        *best = Some(best.map_or(score, |b| b.max(score)));
                    }
                    if let Some(memory) = &result.memory {
                        remembered
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(result.sentence_index, memory.clone());
                    }
                    claims
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(result.claim.clone());
                    let _ = tx.send(QueryEvent::ClaimCheck(result)).await;
                }
                Some(checker)
            })
        };

        let mut answer = String::new();
        let mut sent = 0usize;
        let mut first_token = None;
        let mut failed = None;
        loop {
            let next = tokio::select! {
                biased;
                () = tx.closed() => {
                    failed = Some("the client closed the request".into());
                    break;
                }
                next = tokens.next() => next,
            };
            let Some(piece) = next else { break };
            match piece {
                Ok(text) => {
                    first_token.get_or_insert_with(|| ms(started));
                    answer.push_str(&text);
                    let _ = tx.send(QueryEvent::Token { text }).await;
                    sent = self.flush_sentences(&answer, sent, false, tx, &vtx).await;
                }
                Err(e) => {
                    failed = Some(e.to_string());
                    break;
                }
            }
        }
        match &failed {
            Some(message) => {
                let _ = tx
                    .send(QueryEvent::Error {
                        message: message.clone(),
                    })
                    .await;
                verify_task.abort();
            }
            None => {
                self.flush_sentences(&answer, sent, true, tx, &vtx).await;
            }
        }
        drop(vtx);
        timings.first_token_ms = first_token.unwrap_or_default();
        timings.generate_ms = ms(generation_started);
        let checker = verify_task.await.ok().flatten();
        (timings.verify_ms, timings.verify_queue_ms) =
            *verify_ms.lock().unwrap_or_else(|e| e.into_inner());
        let failure = failed.or_else(|| {
            verify_failed
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
        });
        if let (Some(served), None) = (&served, &failure) {
            self.llm.remember(served, policy, &request, &answer);
        }

        let claims = std::mem::take(&mut *claims.lock().unwrap_or_else(|e| e.into_inner()));
        let (mut reader, reader_ms) = read
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .unwrap_or_default();
        timings.reader_ms = reader_ms;
        if let Some(r) = reader.as_mut() {
            r.in_answer = claims.iter().any(|c| c.answer_span.is_some());
        }
        answer_checks(&mut slot_checks, &claims, reader.as_ref());
        let completeness = completeness(slot_checks);
        let support = verify.then(|| support(&claims)).flatten();
        let missing = completeness
            .as_ref()
            .filter(|_| slots || complete)
            .and_then(|c| missing_slot(c, complete));
        let refused = answer.trim().starts_with(REFUSAL.trim_end_matches('.'));
        let strict = verify && pipeline.verify.strict;
        let partial = strict && req.partial.unwrap_or(pipeline.verify.partial);
        let coverage = coverage(&judged(&claims, partial));
        let signals = Signals {
            coverage: coverage.or(verify.then_some(0.0)),
            reader_margin: reader.as_ref().map(|r| r.margin),
            ..retrieval.signals
        };
        let post = calibration.after_generation(&signals);
        let none_supported = !claims.iter().any(|c| c.verdict == Verdict::Supported);
        let relevance = *relevance.lock().unwrap_or_else(|e| e.into_inner());
        let off_topic = relevance_min
            .zip(relevance)
            .is_some_and(|(min, best)| best < min);
        let abstain = if failure.is_some() {
            None
        } else if refused {
            Some((
                AbstainReason::NoEvidence,
                "The generator found no answer in the sources.".to_string(),
                serde_json::json!({ "reason": AbstainReason::NoEvidence, "stage": "generation" }),
            ))
        } else if (verify && !post.answer) || (strict && none_supported) {
            let message = if verify && !post.answer {
                "Most of this answer is not supported by the retrieved evidence."
            } else {
                "No sentence of this answer is fully supported by the retrieved evidence."
            }
            .to_string();
            let record = serde_json::json!({ "reason": AbstainReason::UnsupportedAnswer, "stage": "verification", "message": message });
            Some((AbstainReason::UnsupportedAnswer, message, record))
        } else if off_topic {
            let message =
                "The evidence supports this text, but it does not answer the question.".to_string();
            let record = serde_json::json!({ "reason": AbstainReason::OffTopic, "stage": "verification", "message": message, "relevance": relevance });
            Some((AbstainReason::OffTopic, message, record))
        } else {
            missing.map(|gap| {
                let message = format!(
                    "The question asks for {}; the evidence has none.",
                    gap.slot.describe()
                );
                let record = serde_json::json!({ "reason": AbstainReason::MissingSlot, "stage": "completeness", "message": message, "slot": gap.slot });
                (AbstainReason::MissingSlot, message, record)
            })
        };
        let confidence = post.confidence;
        let abstain_message = match abstain {
            Some((reason, message, record)) => {
                let _ = tx
                    .send(QueryEvent::Abstain {
                        reason,
                        confidence,
                        message: message.clone(),
                    })
                    .await;
                trace.abstain = Some(record);
                Some(message)
            }
            None => None,
        };
        let abstained = abstain_message.is_some();
        let status = match (&failure, abstained, strict) {
            (Some(_), _, _) => AnswerStatus::Failed,
            (None, true, _) => AnswerStatus::Abstained,
            (None, false, true) => AnswerStatus::Verified,
            (None, false, false) => AnswerStatus::Provisional,
        };
        let repairs = match (&pipeline.verify.repair, checker) {
            (Some(config), Some(checker)) if status == AnswerStatus::Verified => {
                let repairing = Instant::now();
                let rewriter = served
                    .as_ref()
                    .filter(|_| self.llm.generation_allowed(policy))
                    .map(|provider| Rewriter {
                        provider: provider.clone(),
                        policy,
                        model: request.model.clone(),
                        label: generator.clone(),
                    });
                let records = Repairing {
                    config,
                    checker,
                    found: reader.clone(),
                    llm: &self.llm,
                    rewriter,
                }
                .run(&claims)
                .await;
                timings.repair_ms = ms(repairing);
                records
            }
            _ => Vec::new(),
        };
        let verified_answer =
            (status == AnswerStatus::Verified).then(|| released_text(&answer, &claims, &repairs));
        let dropped = if verified_answer.is_some() {
            let mut dropped = dropped(&claims);
            dropped.retain(|i| {
                !repairs
                    .iter()
                    .any(|r| r.sentence_index == *i && r.outcome == RepairOutcome::Repaired)
            });
            dropped
        } else {
            Vec::new()
        };
        let noted = completeness.as_ref().filter(|c| {
            complete && !abstained && failure.is_none() && c.status == CompletenessStatus::Partial
        });
        let repaired = repairs.iter().any(|r| r.outcome == RepairOutcome::Repaired);
        trace.completeness_note = noted
            .filter(|_| repaired)
            .and_then(|c| partial_note("", c))
            .map(|note| note.trim_start().to_string());
        let verified_answer = match noted {
            Some(c) => {
                let shown = verified_answer.as_deref().unwrap_or(&answer);
                match partial_note(shown, &supplied(c, &repairs)) {
                    Some(text) => Some(text),
                    None => verified_answer,
                }
            }
            None => verified_answer,
        };
        timings.total_ms = ms(started);
        self.admission.record(&timings);
        self.metrics.observe("answer_total", timings.total_ms);
        if timings.first_token_ms > 0.0 {
            self.metrics.observe("first_token", timings.first_token_ms);
        }
        if timings.verify_ms > 0.0 {
            self.metrics.observe("verify", timings.verify_ms);
            self.metrics
                .observe("verify_queue", timings.verify_queue_ms);
        }
        trace.timings = timings;
        trace.claims = claims;
        trace.repairs = repairs;
        trace.coverage = coverage;
        let lineage = used_verifier
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .map(|backend| {
                models.insert(0, ("verifier", backend.clone()));
                Lineage { backend, models }
            });
        let remembered = std::mem::take(&mut *remembered.lock().unwrap_or_else(|e| e.into_inner()));
        self.finish(
            tx,
            trace,
            Finished {
                exposures: std::mem::take(&mut retrieval.exposures),
                answer,
                verified_answer,
                status,
                error: failure,
                abstain_message,
                confidence,
                coverage,
                relevance,
                generator,
                support,
                completeness,
                reader,
                dropped,
                lineage,
                asker,
                remembered,
            },
        )
        .await;
        Ok(())
    }

    async fn verify_models(
        &self,
        verify_model: Option<String>,
        judge_model: Option<(String, f32)>,
        policy: LlmPolicy,
    ) -> lumen_core::Result<Option<VerifyModels>> {
        let Some(id) = verify_model else {
            return Ok(None);
        };
        let verifier = self.verifier(&id, policy).await?;
        let judge = match judge_model {
            Some((id, min)) => Some((self.reranker(&id).await?, min)),
            None => None,
        };
        Ok(Some((verifier, judge)))
    }

    async fn flush_sentences(
        &self,
        answer: &str,
        sent: usize,
        last: bool,
        tx: &mpsc::Sender<QueryEvent>,
        vtx: &mpsc::UnboundedSender<(usize, String, (usize, usize))>,
    ) -> usize {
        let ranges = answer_sentences(answer);
        let pending = answer.trim_end().ends_with('[')
            || answer
                .rsplit_once('[')
                .is_some_and(|(_, tail)| !tail.contains(']'));
        let held = if last {
            0
        } else if pending {
            2
        } else {
            1
        };
        let complete = ranges.len().saturating_sub(held);
        for (i, &(s, e)) in ranges.iter().enumerate().take(complete).skip(sent) {
            let sentence = &answer[s..e];
            let tags = citations(sentence);
            let _ = tx
                .send(QueryEvent::Citation {
                    sentence_index: i,
                    source_tags: tags,
                })
                .await;
            let offsets = (answer[..s].chars().count(), answer[..e].chars().count());
            let _ = vtx.send((i, sentence.to_string(), offsets));
        }
        complete.max(sent)
    }

    async fn finish(
        self: &Arc<Self>,
        tx: &mpsc::Sender<QueryEvent>,
        mut trace: TraceRecord,
        done: Finished,
    ) {
        let Finished {
            exposures,
            answer,
            verified_answer,
            status,
            error,
            abstain_message,
            confidence,
            coverage,
            relevance,
            generator,
            support,
            completeness,
            reader,
            dropped,
            lineage,
            asker,
            remembered,
        } = done;
        let abstained = status == AnswerStatus::Abstained;
        trace.shown_answer = settle(Outcome {
            status,
            answer: &answer,
            verified_answer: verified_answer.as_deref(),
            abstain_message: abstain_message.as_deref(),
            error: error.as_deref(),
        })
        .ok()
        .map(|shown| shown.text);
        trace.status = Some(status);
        trace.abstained = abstained;
        trace.answer = Some(answer.clone());
        trace.confidence = Some(confidence);
        trace.generator = Some(generator.clone());
        self.metrics
            .inc("answers_total", &format!("abstained=\"{abstained}\""));
        let _ = tx
            .send(QueryEvent::Done {
                trace_id: trace.id.clone(),
                answer,
                verified_answer,
                abstained,
                confidence,
                coverage,
                relevance,
                generator,
                timings: trace.timings.clone(),
                support,
                completeness,
                reader,
                dropped,
                repairs: trace.repairs.clone(),
                status,
                error,
            })
            .await;
        let engine = self.clone();
        tokio::spawn(async move {
            let claims = match &lineage {
                Some(lineage) if !trace.claims.is_empty() => {
                    let model_id = engine.model_id(&lineage.models).await;
                    let mut claims = answer_claims(
                        &trace,
                        &lineage.backend,
                        &model_id,
                        &engine.config.sampling,
                        &remembered,
                    );
                    claims.iter_mut().for_each(|c| c.asker.clone_from(&asker));
                    let store = engine.store.clone();
                    tokio::task::spawn_blocking(move || {
                        if let Err(e) = store.mark_memory(&mut claims) {
                            tracing::warn!(error = %e, "claim memory lookup failed");
                        }
                        claims
                    })
                    .await
                    .unwrap_or_default()
                }
                _ => Vec::new(),
            };
            engine.write_trace(trace, claims, exposures);
        });
    }

    pub fn record_retrieval(self: &Arc<Self>, retrieval: &Retrieval, origin: &str) -> String {
        let id = new_id();
        let trace = TraceRecord {
            id: id.clone(),
            collection_id: Some(retrieval.collection.id.clone()),
            index_id: Some(retrieval.index.id.clone()),
            kind: "retrieve".into(),
            origin: origin.into(),
            query: retrieval.query.clone(),
            answer: None,
            abstained: false,
            confidence: Some(
                self.calibration_for(&retrieval.collection.id)
                    .confidence(&retrieval.signals),
            ),
            coverage: None,
            top_score: Some(retrieval.signals.top_score),
            generator: None,
            timings: retrieval.timings.clone(),
            hits: retrieval.hits.clone(),
            sources: retrieval.sources.clone(),
            claims: vec![],
            repairs: Vec::new(),
            abstain: None,
            status: None,
            shown_answer: None,
            completeness_note: None,
            created_at: now_ms(),
        };
        let store = self.store.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(e) = store.insert_trace(&trace) {
                tracing::warn!(error = %e, "failed to write trace");
            }
        });
        id
    }
}
