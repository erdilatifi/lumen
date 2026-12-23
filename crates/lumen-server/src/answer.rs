mod check;
mod compose;
mod decide;
mod find;
mod prepare;
mod record;

use std::sync::Arc;
use std::time::Instant;

use lumen_core::events::QueryEvent;
use serde::Deserialize;
use tokio::sync::mpsc;
use utoipa::ToSchema;

use crate::engine::Engine;
use crate::intervene::EvidenceEdits;
use crate::retrieve::RetrieveRequest;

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

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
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
        let setup = self.prepare_answer(req, origin, asker)?;
        let mut run = self.find_evidence(setup, tx).await?;
        if let Some((reason, message)) = self.decide_before_generation(&run).await? {
            self.record_refusal(run, reason, message, tx).await;
            return Ok(());
        }
        let (tokens, generation) = self.open_generation(&run, tx).await;
        let checking = self.start_checking(&run, generation.policy, tx).await;
        let mut draft = self
            .compose_answer(&run, tokens, &generation, &checking, tx)
            .await;
        let mut checked = checking.finish().await;
        let timings = &mut run.trace.timings;
        timings.first_token_ms = draft.first_token_ms;
        timings.generate_ms = draft.generate_ms;
        timings.verify_ms = checked.verify_ms;
        timings.verify_queue_ms = checked.verify_queue_ms;
        timings.reader_ms = checked.reader_ms;
        draft.failed = draft.failed.or_else(|| checked.failed.take());
        if let (Some(served), None) = (&generation.served, &draft.failed) {
            self.llm.remember(
                served,
                generation.policy,
                &generation.request,
                &draft.answer,
            );
        }
        let verdicts = self
            .decide_answer(
                &mut run,
                &generation,
                &draft.answer,
                draft.failed.as_deref(),
                &mut checked,
                tx,
            )
            .await;
        self.record_answer(run, generation, draft, checked, verdicts, tx)
            .await;
        Ok(())
    }
}
