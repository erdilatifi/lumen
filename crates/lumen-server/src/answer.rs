mod chat;
mod check;
mod compose;
mod decide;
mod find;
mod history;
mod keep;
mod memory_words;
mod origin;
mod prepare;
mod recall;
mod record;
mod relate;
mod scope;
mod sections;

use std::sync::Arc;
use std::time::Instant;

use lumen_core::Error;
use lumen_core::abstain::AbstainReason;
use lumen_core::events::{AnswerMode, AnswerStatus, QueryEvent, StageTimings};
use lumen_core::provenance::{FileOrigin, Provenance};
use serde::Deserialize;
use tokio::sync::mpsc;
use utoipa::ToSchema;

use crate::engine::Engine;
use crate::intervene::EvidenceEdits;
use crate::retrieve::{MAX_QUERY_CHARS, RetrieveRequest};
use compose::refuses;
use history::{History, place};
use keep::{Kept, open_exchange};
use lumen_store::LOCAL_WORKSPACE;
use prepare::Setup;
use sections::Shown;
pub(crate) use sections::sort_sentences;

pub use crate::verify::REFUSAL;
pub use scope::AnswerScope;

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
    #[serde(default)]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub mode: Option<AnswerMode>,
    #[serde(default)]
    pub memory: Option<bool>,
}

pub(crate) struct Conversing {
    scope: AnswerScope,
    history: History,
    message: Option<String>,
    unsearched: Vec<String>,
    origins: Vec<FileOrigin>,
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

pub const WEAK_EVIDENCE_MESSAGE: &str =
    "The retrieved evidence is too weak to answer this question.";

pub const NO_SOURCES_MESSAGE: &str = "This project has no indexed sources to answer from.";

fn not_searched(collections: &[String]) -> Option<String> {
    (!collections.is_empty()).then(|| {
        format!(
            "These collections could not be searched: {}.",
            collections.join(", ")
        )
    })
}

async fn no_sources(setup: Setup, tx: &mpsc::Sender<QueryEvent>) {
    let Shown { basis, sections } = Shown::not_found();
    let events = [
        QueryEvent::Abstain {
            reason: AbstainReason::NoEvidence,
            confidence: 0.0,
            message: NO_SOURCES_MESSAGE.into(),
        },
        QueryEvent::Sections {
            basis,
            sections,
            unsearched: Vec::new(),
            provenance: Provenance::default(),
        },
        QueryEvent::Done {
            trace_id: setup.trace_id,
            answer: String::new(),
            verified_answer: None,
            abstained: true,
            confidence: 0.0,
            coverage: None,
            relevance: None,
            generator: "none".into(),
            timings: StageTimings::default(),
            status: AnswerStatus::Abstained,
            error: None,
            support: None,
            completeness: None,
            reader: None,
            dropped: Vec::new(),
            repairs: Vec::new(),
        },
    ];
    for event in events {
        let _ = tx.send(event).await;
    }
}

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

    pub fn answer_in(
        self: &Arc<Self>,
        scope: AnswerScope,
        req: AnswerRequest,
        origin: &str,
    ) -> lumen_core::Result<mpsc::Receiver<QueryEvent>> {
        let mut history = scope
            .project
            .as_ref()
            .map_or_else(History::default, |p| History::new(&p.instructions, &p.goal));
        let query = req.retrieve.query.trim();
        let size = query.chars().count();
        if size == 0 || size > MAX_QUERY_CHARS {
            return Err(Error::Invalid(format!(
                "query must be 1 to {MAX_QUERY_CHARS} characters"
            )));
        }
        if let Some(events) = self.memory_command(&scope, req.parent_id.as_deref(), query)? {
            return Ok(events);
        }
        if req.memory == Some(true) {
            history.recall(self.recall(&scope, query)?);
        }
        let exchange = match &scope.conversation {
            Some(c) => {
                let messages = self.store.messages(LOCAL_WORKSPACE, &c.id)?;
                let place = place(&messages, req.parent_id.as_deref(), query)?;
                history.read(&self.store, place.earlier, scope.text_policy)?;
                Some(open_exchange(
                    &self.store,
                    &c.id,
                    &place,
                    query,
                    &scope.asker,
                )?)
            }
            None => None,
        };
        let message = exchange.as_ref().map(|e| e.answer.id.clone());
        let started = QueryEvent::Started {
            mode: scope.mode,
            project_id: scope.project.as_ref().map(|p| p.id.clone()),
            conversation_id: scope.conversation.as_ref().map(|c| c.id.clone()),
            question_id: exchange.map(|e| e.question.id),
            message_id: message.clone(),
        };
        let kept = Kept::new(self.store.clone(), message.clone());
        let conversing = Conversing {
            scope,
            history,
            message,
            unsearched: Vec::new(),
            origins: Vec::new(),
        };
        let (tx, rx) = mpsc::channel(256);
        let (inner, events) = mpsc::channel(256);
        let engine = self.clone();
        let origin = origin.to_string();
        tokio::spawn(async move {
            let working = async move {
                let _ = inner.send(started).await;
                engine
                    .metrics
                    .in_flight
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if let Err(e) = engine.run_scoped(req, &origin, conversing, &inner).await {
                    let _ = inner
                        .send(QueryEvent::Error {
                            message: e.to_string(),
                        })
                        .await;
                }
                engine
                    .metrics
                    .in_flight
                    .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
            };
            tokio::join!(working, kept.pass_on(events, &tx));
        });
        Ok(rx)
    }

    async fn run_scoped(
        self: &Arc<Self>,
        req: AnswerRequest,
        origin: &str,
        conversing: Conversing,
        tx: &mpsc::Sender<QueryEvent>,
    ) -> lumen_core::Result<()> {
        let scope = &conversing.scope;
        let nothing_to_search = scope.sources.is_empty();
        let chat = match scope.mode {
            AnswerMode::Chat => true,
            AnswerMode::Auto => nothing_to_search && self.llm.generation_allowed(scope.text_policy),
            AnswerMode::Sources => false,
        };
        let asker = Some(scope.asker.clone());
        let setup = self.prepare_answer(req, origin, asker, Some(conversing))?;
        if chat {
            return self.chat(setup, tx).await;
        }
        if nothing_to_search {
            no_sources(setup, tx).await;
            return Ok(());
        }
        self.answer_from_sources(setup, tx).await
    }

    async fn run_answer(
        self: &Arc<Self>,
        req: AnswerRequest,
        origin: &str,
        asker: Option<String>,
        tx: &mpsc::Sender<QueryEvent>,
    ) -> lumen_core::Result<()> {
        let setup = self.prepare_answer(req, origin, asker, None)?;
        self.answer_from_sources(setup, tx).await
    }

    async fn answer_from_sources(
        self: &Arc<Self>,
        setup: Setup,
        tx: &mpsc::Sender<QueryEvent>,
    ) -> lumen_core::Result<()> {
        let mut run = self.find_evidence(setup, tx).await?;
        let refusal = self.decide_before_generation(&run).await?;
        if refusal.is_some() && run.becomes_chat(&self.llm) {
            return self.chat(run.setup, tx).await;
        }
        if let Some((reason, message)) = refusal {
            if let Some(found) = run.unsent.take() {
                let _ = tx.send(found).await;
            }
            self.record_refusal(run, reason, message, tx).await;
            return Ok(());
        }
        let (tokens, generation) = self.open_generation(&run, tx).await;
        let checking = self.start_checking(&run, generation.policy, tx).await;
        let mut unsent = run.unsent.take();
        let mut draft = self
            .compose_answer(&run, &mut unsent, tokens, &generation, &checking, tx)
            .await;
        let mut checked = checking.finish().await;
        if draft.failed.is_none() && refuses(&draft.answer) && run.becomes_chat(&self.llm) {
            return self.chat(run.setup, tx).await;
        }
        if let Some(found) = unsent {
            let _ = tx.send(found).await;
        }
        let timings = &mut run.trace.timings;
        timings.first_token_ms = draft.first_token_ms;
        timings.generate_ms = draft.generate_ms;
        timings.verify_ms = checked.verify_ms;
        timings.verify_queue_ms = checked.verify_queue_ms;
        timings.reader_ms = checked.reader_ms;
        draft.failed = draft.failed.or_else(|| checked.failed.take());
        if let (Some(served), None) = (&generation.served, &draft.failed) {
            self.llm
                .remember(served, &generation.request, &draft.answer);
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

pub(crate) fn taken_from(
    store: &lumen_store::Store,
    message: &lumen_store::Message,
    project: lumen_core::types::LlmPolicy,
) -> lumen_core::Result<Option<(String, lumen_core::types::LlmPolicy)>> {
    history::taken_from(store, message, project)
}
