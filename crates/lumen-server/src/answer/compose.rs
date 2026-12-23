use std::time::Instant;

use futures::StreamExt;
use lumen_core::Error;
use lumen_core::events::QueryEvent;
use lumen_core::types::LlmPolicy;
use lumen_llm::{ChatRequest, Message, TokenStream};
use tokio::sync::mpsc;

use super::check::{Checking, Sentence};
use super::find::Run;
use super::ms;
use crate::engine::Engine;
use crate::intervene::source_label;
use crate::retrieve::Retrieval;
use crate::verify::{answer_sentences, citations, extractive_answer};

pub(super) struct Generation {
    pub(super) policy: LlmPolicy,
    pub(super) request: ChatRequest,
    pub(super) label: String,
    pub(super) served: Option<String>,
    started: Instant,
}

pub(super) struct Draft {
    pub(super) answer: String,
    pub(super) failed: Option<String>,
    pub(super) first_token_ms: f64,
    pub(super) generate_ms: f64,
}

fn build_prompt(system: &str, retrieval: &Retrieval, scrubbing: bool) -> Vec<Message> {
    let mut context = String::from("<sources>\n");
    for s in &retrieval.sources {
        let hit = retrieval
            .hits
            .iter()
            .find(|h| s.chunk_ids.contains(&h.chunk.id));
        let label = hit
            .map(|h| source_label(&h.document_uri, &h.chunk.heading_path, scrubbing))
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

impl Engine {
    pub(super) async fn open_generation(
        &self,
        run: &Run,
        tx: &mpsc::Sender<QueryEvent>,
    ) -> (TokenStream, Generation) {
        let retrieval = &run.retrieval;
        let pipeline = &run.setup.pipeline;
        let policy = retrieval.collection.llm_policy;
        let provider = run
            .setup
            .req
            .provider
            .clone()
            .unwrap_or_else(|| pipeline.generation.provider.clone());
        let request = ChatRequest {
            messages: build_prompt(
                &self.config.prompt(&pipeline.generation.prompt),
                retrieval,
                run.setup.scrubbing,
            ),
            model: pipeline.generation.model.clone(),
            max_tokens: pipeline.generation.max_tokens,
            temperature: pipeline.generation.temperature,
        };
        let generation_started = Instant::now();
        let (tokens, label, served) =
            match self.llm.stream(&provider, policy, request.clone()).await {
                Ok(g) => {
                    let label = g.label();
                    (g.tokens, label, Some(g.provider))
                }
                Err(e) => {
                    tracing::warn!(%provider, error = %e, "generation fell back to extractive");
                    if matches!(e, Error::Upstream(_)) {
                        self.report_failed_model(&provider, policy, e.to_string(), tx)
                            .await;
                    }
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

        let generation = Generation {
            policy,
            request,
            label,
            served,
            started: generation_started,
        };
        (tokens, generation)
    }

    async fn report_failed_model(
        &self,
        provider: &str,
        policy: LlmPolicy,
        message: String,
        tx: &mpsc::Sender<QueryEvent>,
    ) {
        let next = self.llm.next_after(provider, policy).await;
        let _ = tx.send(QueryEvent::ModelFailed { message, next }).await;
    }

    pub(super) async fn compose_answer(
        &self,
        run: &Run,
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
                    sent = self
                        .flush_sentences(&answer, sent, false, tx, &checking.feed)
                        .await;
                }
                Err(e) => {
                    if let Some(served) = &generation.served {
                        self.report_failed_model(served, generation.policy, e.to_string(), tx)
                            .await;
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
            None => {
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
