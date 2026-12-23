use std::collections::BTreeMap;
use std::sync::Arc;

use lumen_core::abstain::AbstainReason;
use lumen_core::events::{
    AnswerSection, AnswerStatus, ClaimCheck, Completeness, Outcome, QueryEvent, ReaderOutcome,
    Remembered, SectionLabel, SupportStatus, settle,
};
use lumen_core::now_ms;
use lumen_store::{ClaimRecord, LOCAL_WORKSPACE, TraceRecord, new_id};
use tokio::sync::mpsc;

use super::check::Checked;
use super::compose::{Draft, Generation};
use super::decide::Verdicts;
use super::find::Run;
use super::sections::{Shown, missing, sort_sentences, strict_answer};
use super::{Conversing, ms};
use crate::capture::{Lineage, answer_claims};
use crate::engine::Engine;
use crate::retrieve::Retrieval;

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
    conversing: Option<Conversing>,
    notes: Vec<AnswerSection>,
}

impl Engine {
    pub(super) async fn record_refusal(
        self: &Arc<Self>,
        run: Run,
        reason: AbstainReason,
        message: String,
        tx: &mpsc::Sender<QueryEvent>,
    ) {
        let Run {
            setup,
            mut retrieval,
            before,
            mut trace,
            ..
        } = run;
        let _ = tx
            .send(QueryEvent::Abstain {
                reason,
                confidence: before.confidence,
                message: message.clone(),
            })
            .await;
        trace.timings.total_ms = ms(setup.started);
        self.admission.record(&trace.timings);
        trace.abstained = true;
        trace.abstain =
            Some(serde_json::json!({ "reason": reason, "stage": "retrieval", "message": message }));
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
                confidence: before.confidence,
                coverage: None,
                relevance: None,
                generator: "none".into(),
                support: None,
                completeness: None,
                reader: None,
                dropped: Vec::new(),
                lineage: None,
                asker: setup.asker,
                remembered: BTreeMap::new(),
                conversing: setup.conversing,
                notes: Vec::new(),
            },
        )
        .await;
    }

    pub(super) async fn record_answer(
        self: &Arc<Self>,
        run: Run,
        generation: Generation,
        draft: Draft,
        checked: Checked,
        verdicts: Verdicts,
        tx: &mpsc::Sender<QueryEvent>,
    ) {
        let notes = match verdicts.status {
            AnswerStatus::Verified | AnswerStatus::Provisional
                if run.setup.conversing.is_some() =>
            {
                self.notes(&run, &checked.claims, &verdicts)
            }
            _ => Vec::new(),
        };
        let Run {
            setup,
            mut retrieval,
            mut trace,
            ..
        } = run;
        trace.timings.total_ms = ms(setup.started);
        let timings = &trace.timings;
        self.admission.record(timings);
        self.metrics.observe("answer_total", timings.total_ms);
        if timings.first_token_ms > 0.0 {
            self.metrics.observe("first_token", timings.first_token_ms);
        }
        if timings.verify_ms > 0.0 {
            self.metrics.observe("verify", timings.verify_ms);
            self.metrics
                .observe("verify_queue", timings.verify_queue_ms);
        }
        trace.claims = checked.claims;
        trace.repairs = verdicts.repairs;
        trace.coverage = verdicts.coverage;
        let lineage = checked.verifier.map(|backend| {
            let mut models = vec![("embedder", retrieval.index.embedder.clone())];
            if setup.pipeline.rerank.enabled {
                models.push(("reranker", setup.pipeline.rerank.model.clone()));
            }
            if let Some(id) = &setup.reader_id {
                models.push(("reader", id.to_string()));
            }
            if setup.verify && setup.relevance_min.is_some() {
                models.push(("judge", setup.pipeline.relevance_model().to_string()));
            }
            models.insert(0, ("verifier", backend.clone()));
            Lineage { backend, models }
        });
        self.finish(
            tx,
            trace,
            Finished {
                exposures: std::mem::take(&mut retrieval.exposures),
                answer: draft.answer,
                verified_answer: verdicts.verified_answer,
                status: verdicts.status,
                error: draft.failed,
                abstain_message: verdicts.abstain_message,
                confidence: verdicts.confidence,
                coverage: verdicts.coverage,
                relevance: checked.relevance,
                generator: generation.label,
                support: verdicts.support,
                completeness: verdicts.completeness,
                reader: checked.reader,
                dropped: verdicts.dropped,
                lineage,
                asker: setup.asker,
                remembered: checked.remembered,
                conversing: setup.conversing,
                notes,
            },
        )
        .await;
    }

    fn notes(&self, run: &Run, claims: &[ClaimCheck], verdicts: &Verdicts) -> Vec<AnswerSection> {
        let disagreements = self.disagreements(run, claims).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "failed to compare the sources");
            AnswerSection::new(SectionLabel::Disagreement, String::new())
        });
        let told = run.setup.complete && !run.setup.automatic();
        let completeness = verdicts.completeness.as_ref().filter(|_| !told);
        vec![disagreements, missing(completeness, claims)]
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
            conversing,
            notes,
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
        if let Some(conversing) = &conversing
            && status != AnswerStatus::Failed
        {
            let shown = if conversing.scope.automatic() && status != AnswerStatus::Abstained {
                sort_sentences(&answer, &trace.claims)
            } else {
                strict_answer(status, &answer, verified_answer.as_deref())
            }
            .with_notes(notes);
            trace.shown_answer = shown.display().or(trace.shown_answer);
            let Shown { basis, sections } = shown;
            let _ = tx.send(QueryEvent::Sections { basis, sections }).await;
        }
        let message = conversing.and_then(|c| c.message);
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
            engine.keep_trace(trace, claims, exposures, message);
        });
    }

    pub(super) fn keep_trace(
        self: &Arc<Self>,
        trace: TraceRecord,
        claims: Vec<ClaimRecord>,
        exposures: Vec<lumen_store::Exposure>,
        message: Option<String>,
    ) {
        let id = trace.id.clone();
        let written = self.write_trace(trace, claims, exposures);
        let Some(message) = message else { return };
        let store = self.store.clone();
        tokio::spawn(async move {
            let linked = written
                .await
                .is_ok()
                .then(|| store.link_trace(LOCAL_WORKSPACE, &message, &id));
            if let Some(Err(e)) = linked {
                tracing::warn!(error = %e, "failed to link a trace to its message");
            }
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
