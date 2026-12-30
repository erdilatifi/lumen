use std::collections::HashMap;
use std::sync::Arc;

use lumen_core::Result;
use lumen_core::events::ClaimCheck;
use lumen_core::pack::Source;
use lumen_core::types::{Chunk, LlmPolicy};
use lumen_store::{Part, PartContent};
use lumen_verify::claims::{Evidence, check};

use crate::answer::{REFUSAL, sort_sentences};
use crate::engine::Engine;
use crate::verify::answer_sentences;

pub(super) async fn checked(
    engine: &Arc<Engine>,
    policy: LlmPolicy,
    question: String,
    answer: &str,
    read: &[String],
) -> Vec<Part> {
    let claims = match claims(engine, policy, question, answer, read).await {
        Ok(claims) => claims,
        Err(error) => {
            tracing::warn!(%error, "the answer of an agent task was not checked");
            Vec::new()
        }
    };
    sorted(answer, &claims)
}

fn sorted(answer: &str, claims: &[ClaimCheck]) -> Vec<Part> {
    let parts: Vec<Part> = sort_sentences(answer, claims)
        .sections
        .into_iter()
        .map(|section| {
            Part::Known(PartContent::Section {
                label: section.label,
                text: section.text,
            })
        })
        .collect();
    if parts.is_empty() && !answer.is_empty() {
        vec![Part::text(REFUSAL)]
    } else {
        parts
    }
}

async fn claims(
    engine: &Arc<Engine>,
    policy: LlmPolicy,
    question: String,
    answer: &str,
    read: &[String],
) -> Result<Vec<ClaimCheck>> {
    let verify = &engine.config.pipeline.verify;
    if !verify.enabled || read.is_empty() || answer.is_empty() {
        return Ok(Vec::new());
    }
    let id = engine.served_verifier(&verify.model).await;
    let (verifier, _) = engine.strict_verifier(&id, policy).await?;
    let (sources, chunks) = evidence(read);
    let glossary = engine.config.glossary.clone();
    let staged = verify.staged;
    let answer = answer.to_owned();
    tokio::task::spawn_blocking(move || {
        let evidence = Evidence {
            question: &question,
            sources: &sources,
            chunks: &chunks,
        };
        answer_sentences(&answer)
            .into_iter()
            .enumerate()
            .map(|(index, (start, end))| {
                let offsets = (
                    answer[..start].chars().count(),
                    answer[..end].chars().count(),
                );
                let claim = check(
                    verifier.as_ref(),
                    index,
                    &answer[start..end],
                    offsets,
                    evidence,
                    staged,
                )?;
                Ok(lumen_verify::typed::apply(
                    claim,
                    &glossary,
                    &lumen_verify::typed::SHIPPED,
                ))
            })
            .collect()
    })
    .await
    .map_err(|error| lumen_core::Error::Storage(error.to_string()))?
}

fn evidence(read: &[String]) -> (Vec<Source>, HashMap<String, Chunk>) {
    let mut sources = Vec::with_capacity(read.len());
    let mut chunks = HashMap::with_capacity(read.len());
    for (index, text) in read.iter().enumerate() {
        let id = format!("T{}", index + 1);
        let end = text.chars().count();
        sources.push(Source {
            tag: id.clone(),
            document_id: id.clone(),
            revision: 1,
            chunk_ids: vec![id.clone()],
            start: 0,
            end,
            text: text.clone(),
            tokens: 0,
            score: 1.0,
        });
        chunks.insert(
            id.clone(),
            Chunk {
                id: id.clone(),
                index_id: String::new(),
                document_id: id,
                revision: 1,
                ordinal: 0,
                start: 0,
                end,
                heading_path: Vec::new(),
                text: text.clone(),
                tokens: 0,
            },
        );
    }
    (sources, chunks)
}
