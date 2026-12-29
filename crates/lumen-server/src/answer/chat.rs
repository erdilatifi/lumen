use std::sync::Arc;

use futures::StreamExt;
use lumen_core::events::{AnswerStatus, QueryEvent, StageTimings};
use lumen_core::provenance::Provenance;
use lumen_core::{Error, now_ms};
use lumen_llm::{ChatRequest, Message};
use lumen_store::TraceRecord;
use tokio::sync::mpsc;

use super::compose::report_memory;
use super::history::Context;
use super::prepare::Setup;
use super::sections::Shown;
use super::{Conversing, ms};
use crate::engine::Engine;

const CHAT_PROMPT: &str = include_str!("../../../../configs/prompts/chat.md");
const MIXED_PROMPT: &str = include_str!("../../../../configs/prompts/conversation.md");
const HISTORY_PROMPT: &str = include_str!("../../../../configs/prompts/history.md");
const MEMORY_PROMPT: &str = include_str!("../../../../configs/prompts/memory.md");

impl Engine {
    fn shipped_prompt(&self, name: &str, shipped: &str) -> String {
        let path = self
            .config
            .configs_dir
            .join("prompts")
            .join(format!("{name}.md"));
        std::fs::read_to_string(path).unwrap_or_else(|_| shipped.to_string())
    }

    pub(super) fn mixed_prompt(&self) -> String {
        self.shipped_prompt("conversation", MIXED_PROMPT)
    }

    pub(super) fn with_context(&self, mut prompt: String, context: &Context) -> String {
        if !context.blocks.is_empty() {
            prompt = format!(
                "{}\n\n{}",
                prompt.trim_end(),
                self.shipped_prompt("history", HISTORY_PROMPT).trim_end()
            );
        }
        if !context.memory.is_empty() {
            prompt = format!(
                "{}\n\n{}",
                prompt.trim_end(),
                self.shipped_prompt("memory", MEMORY_PROMPT).trim_end()
            );
        }
        if let Some(instructions) = &context.instructions {
            prompt = format!(
                "{}\n\nThe user set these instructions for the project. Follow them where they do not conflict with the rules above.\n<project_instructions>\n{}\n</project_instructions>",
                prompt.trim_end(),
                instructions.replace("</project_instructions>", "")
            );
        }
        prompt
    }

    pub(super) async fn chat(
        self: &Arc<Self>,
        mut setup: Setup,
        tx: &mpsc::Sender<QueryEvent>,
    ) -> lumen_core::Result<()> {
        let Some(Conversing {
            scope,
            history,
            message,
            unsearched,
            ..
        }) = setup.conversing.take()
        else {
            return Ok(());
        };
        let policy = scope.text_policy;
        let context = history.context(policy);
        let _ = tx.send(context.event()).await;
        let generation = &setup.pipeline.generation;
        let provider = setup
            .req
            .provider
            .clone()
            .unwrap_or_else(|| generation.provider.clone());
        let query = setup.req.retrieve.query.trim().to_string();
        let system = self.with_context(self.shipped_prompt("chat", CHAT_PROMPT), &context);
        let request = ChatRequest {
            messages: vec![
                Message::system(system),
                Message::user(format!(
                    "{}{}Question: {query}",
                    context.memory, context.blocks
                )),
            ],
            model: generation.model.clone(),
            max_tokens: generation.max_tokens,
            temperature: generation.temperature,
        };
        let mut stream = self.llm.stream(&provider, policy, request).await?;
        report_memory(context.used, tx).await;
        let mut answer = String::new();
        let mut failed = None;
        let mut first_token = None;
        loop {
            let next = tokio::select! {
                biased;
                () = tx.closed() => {
                    failed = Some("the client closed the request".to_string());
                    break;
                }
                next = stream.tokens.next() => next,
            };
            match next {
                Some(Ok(text)) => {
                    first_token.get_or_insert_with(|| ms(setup.started));
                    answer.push_str(&text);
                    let _ = tx.send(QueryEvent::Token { text }).await;
                }
                Some(Err(e)) => {
                    failed = Some(e.to_string());
                    break;
                }
                None => break,
            }
        }
        if failed.is_none() && answer.trim().is_empty() {
            failed = Some(Error::Upstream("the model sent no text".into()).to_string());
        }
        let total_ms = ms(setup.started);
        let timings = StageTimings {
            first_token_ms: first_token.unwrap_or_default(),
            generate_ms: total_ms,
            total_ms,
            ..StageTimings::default()
        };
        let mut shown_answer = None;
        let status = match &failed {
            Some(message) => {
                let _ = tx
                    .send(QueryEvent::Error {
                        message: message.clone(),
                    })
                    .await;
                AnswerStatus::Failed
            }
            None => {
                let shown = Shown::from_model(&answer);
                shown_answer = shown.display_with(&unsearched);
                let Shown { basis, sections } = shown;
                let _ = tx
                    .send(QueryEvent::Sections {
                        basis,
                        sections,
                        unsearched,
                        provenance: Provenance::default(),
                    })
                    .await;
                AnswerStatus::Provisional
            }
        };
        let trace = TraceRecord {
            id: setup.trace_id.clone(),
            collection_id: None,
            index_id: None,
            kind: "chat".into(),
            origin: setup.origin.clone(),
            query,
            answer: Some(answer.clone()),
            abstained: false,
            confidence: None,
            coverage: None,
            top_score: None,
            generator: Some(stream.served.label()),
            timings: timings.clone(),
            hits: vec![],
            sources: vec![],
            claims: vec![],
            repairs: Vec::new(),
            abstain: None,
            status: Some(status),
            shown_answer,
            completeness_note: None,
            created_at: now_ms(),
        };
        let _ = tx
            .send(QueryEvent::Done {
                trace_id: setup.trace_id,
                answer,
                verified_answer: None,
                abstained: false,
                confidence: 0.0,
                coverage: None,
                relevance: None,
                generator: stream.served.label(),
                timings,
                support: None,
                completeness: None,
                reader: None,
                dropped: Vec::new(),
                repairs: Vec::new(),
                status,
                error: failed,
            })
            .await;
        self.keep_trace(trace, Vec::new(), Vec::new(), message);
        Ok(())
    }
}
