use std::time::Instant;

use futures::StreamExt;
use lumen_core::Error;
use lumen_core::events::QueryEvent;
use lumen_core::provenance::FileOrigin;
use lumen_core::types::{LlmPolicy, ModelOffer};
use lumen_llm::{ChatRequest, Message, Served, TokenStream};
use tokio::sync::mpsc;

use super::check::{Checking, Sentence};
use super::find::Run;
use super::history::as_data;
use super::{REFUSAL, ms};
use crate::engine::Engine;
use crate::intervene::source_label;
use crate::retrieve::Retrieval;
use crate::verify::{answer_sentences, citations, extractive_answer};

pub(super) struct Generation {
    pub(super) policy: LlmPolicy,
    pub(super) request: ChatRequest,
    pub(super) label: String,
    pub(super) served: Option<Served>,
    started: Instant,
}

pub(super) struct Draft {
    pub(super) answer: String,
    pub(super) failed: Option<String>,
    pub(super) first_token_ms: f64,
    pub(super) generate_ms: f64,
}

pub(super) fn refuses(answer: &str) -> bool {
    answer.trim().starts_with(REFUSAL.trim_end_matches('.'))
}

fn may_refuse(answer: &str) -> bool {
    let answer = answer.trim_start();
    REFUSAL.starts_with(answer) || refuses(answer)
}

fn build_prompt(
    system: &str,
    before: &str,
    retrieval: &Retrieval,
    origins: &[FileOrigin],
    scrubbing: bool,
) -> Vec<Message> {
    let mut context = format!("{before}<sources>\n");
    for s in &retrieval.sources {
        let hit = retrieval
            .hits
            .iter()
            .find(|h| s.chunk_ids.contains(&h.chunk.id));
        let label = hit
            .map(|h| source_label(&h.document_uri, &h.chunk.heading_path, scrubbing))
            .unwrap_or_default();
        let label = match origins.iter().find(|o| o.document_id == s.document_id) {
            Some(origin) => format!("{label}; {}", origin.details()),
            None => label,
        };
        context.push_str(&format!(
            "[{}] ({})\n{}\n\n",
            s.tag,
            as_data(&label),
            as_data(&s.text)
        ));
    }
    context.push_str("</sources>\n\n");
    context.push_str(&format!("Question: {}", retrieval.query));
    vec![Message::system(system), Message::user(context)]
}

fn word_stream(text: String) -> TokenStream {
    let words: Vec<String> = text.split_inclusive(' ').map(String::from).collect();
    futures::stream::iter(words.into_iter().map(Ok)).boxed()
}

async fn report_failed_model(
    error: &Error,
    next: impl Future<Output = Option<ModelOffer>>,
    tx: &mpsc::Sender<QueryEvent>,
) {
    let (Error::Upstream(message) | Error::SpendingLimit(message)) = error else {
        return;
    };
    let message = message.clone();
    let next = next.await;
    let _ = tx.send(QueryEvent::ModelFailed { message, next }).await;
}

pub(super) async fn report_memory(facts: Vec<String>, tx: &mpsc::Sender<QueryEvent>) {
    if !facts.is_empty() {
        let _ = tx.send(QueryEvent::Memory { facts }).await;
    }
}

impl Engine {
    pub(super) async fn open_generation(
        &self,
        run: &Run,
        tx: &mpsc::Sender<QueryEvent>,
    ) -> (TokenStream, Generation) {
        let retrieval = &run.retrieval;
        let pipeline = &run.setup.pipeline;
        let policy = run.setup.policy(retrieval.collection.llm_policy);
        let provider = run
            .setup
            .req
            .provider
            .clone()
            .unwrap_or_else(|| pipeline.generation.provider.clone());
        let mut system = match run.setup.automatic() {
            true => self.mixed_prompt(),
            false => self.config.prompt(&pipeline.generation.prompt),
        };
        let mut before = String::new();
        let mut used = Vec::new();
        let mut origins = &[][..];
        if let Some(conversing) = &run.setup.conversing {
            let context = conversing.history.context(policy);
            let _ = tx.send(context.event()).await;
            system = self.with_context(system, &context);
            before = context.memory + &context.blocks;
            used = context.used;
            origins = &conversing.origins;
        }
        let request = ChatRequest {
            messages: build_prompt(&system, &before, retrieval, origins, run.setup.scrubbing),
            model: pipeline.generation.model.clone(),
            max_tokens: pipeline.generation.max_tokens,
            temperature: pipeline.generation.temperature,
        };
        let generation_started = Instant::now();
        let (tokens, label, served) =
            match self.llm.stream(&provider, policy, request.clone()).await {
                Ok(g) => {
                    report_memory(used, tx).await;
                    (g.tokens, g.served.label(), Some(g.served))
                }
                Err(e) => {
                    tracing::warn!(%provider, error = %e, "generation fell back to extractive");
                    let next = self.llm.next_after(&provider, policy);
                    report_failed_model(&e, next, tx).await;
                    let reason = match e {
                        Error::Policy(_) if !self.llm.generation_allowed(policy) => "no_llm",
                        Error::Policy(_) => "llm_policy",
                        Error::SpendingLimit(_) => "spending_limit",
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

        let generation = Generation {
            policy,
            request,
            label,
            served,
            started: generation_started,
        };
        (tokens, generation)
    }

    pub(super) async fn compose_answer(
        &self,
        run: &Run,
        unsent: &mut Option<QueryEvent>,
        mut tokens: TokenStream,
        generation: &Generation,
        checking: &Checking,
        tx: &mpsc::Sender<QueryEvent>,
    ) -> Draft {
        let started = run.setup.started;
        let mut answer = String::new();
        let mut sent = 0usize;
        let mut first_token = None;
        let mut failed = None;
        let mut held = run.setup.automatic();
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
                    let text = match held {
                        true if may_refuse(&answer) => continue,
                        true => answer.clone(),
                        false => text,
                    };
                    held = false;
                    if let Some(found) = unsent.take() {
                        let _ = tx.send(found).await;
                    }
                    let _ = tx.send(QueryEvent::Token { text }).await;
                    sent = self
                        .flush_sentences(&answer, sent, false, tx, &checking.feed)
                        .await;
                }
                Err(e) => {
                    if let Some(served) = &generation.served {
                        let next = self.llm.next_after_served(served, generation.policy);
                        report_failed_model(&e, next, tx).await;
                    }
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
                checking.task.abort();
            }
            None if held && refuses(&answer) => {}
            None => {
                if let Some(found) = unsent.take() {
                    let _ = tx.send(found).await;
                }
                if held && !answer.is_empty() {
                    let text = answer.clone();
                    let _ = tx.send(QueryEvent::Token { text }).await;
                }
                self.flush_sentences(&answer, sent, true, tx, &checking.feed)
                    .await;
            }
        }
        Draft {
            answer,
            failed,
            first_token_ms: first_token.unwrap_or_default(),
            generate_ms: ms(generation.started),
        }
    }

    async fn flush_sentences(
        &self,
        answer: &str,
        sent: usize,
        last: bool,
        tx: &mpsc::Sender<QueryEvent>,
        vtx: &mpsc::UnboundedSender<Sentence>,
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
}
