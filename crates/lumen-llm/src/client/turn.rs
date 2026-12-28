use futures::stream::{BoxStream, StreamExt};
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result};

use super::{ChatRequest, LineStream, LlmClient, hide_key, pass_over};
use crate::content::{Tools, TurnEvent};
use crate::decode::Decoder;
use crate::wire::ProviderKind;

pub type TurnStream = BoxStream<'static, Result<TurnEvent>>;

pub struct TurnGeneration {
    pub events: TurnStream,
    pub provider: String,
    pub model: String,
}

impl TurnGeneration {
    pub fn label(&self) -> String {
        format!("{}/{}", self.provider, self.model)
    }
}

impl LlmClient {
    pub async fn turn(
        &self,
        provider: &str,
        policy: LlmPolicy,
        request: ChatRequest,
        tools: &Tools,
    ) -> Result<TurnGeneration> {
        if self.providers.iter().any(|p| p.judge.is_some()) {
            return Err(Error::Policy("a judge may not take a tool turn".into()));
        }
        let mut failed = Vec::new();
        for (p, model) in self.choices(provider, policy, &request)? {
            let kind = p.config.kind;
            let body = kind.turn_body(&model, &request, tools)?;
            match self.open(p, &p.http, &model, &body).await {
                Ok(lines) => {
                    return Ok(TurnGeneration {
                        events: events(kind, p.config.name.clone(), p.api_key.clone(), lines),
                        provider: p.config.name.clone(),
                        model,
                    });
                }
                Err(error) => pass_over(p, error, &mut failed),
            }
        }
        Err(Error::Upstream(failed.join("; ")))
    }
}

fn events(
    kind: ProviderKind,
    name: String,
    key: Option<String>,
    mut lines: LineStream,
) -> TurnStream {
    async_stream::try_stream! {
        let mut decoder = Decoder::new(kind);
        while let Some(line) = lines.next().await {
            let text = decoder
                .line(&line?)
                .map_err(|message| Error::Upstream(format!("{name}: {}", hide_key(&message, key.as_deref()))))?;
            if let Some(text) = text {
                yield TurnEvent::Text(text);
            }
            let unseen = decoder.take_unseen();
            if unseen > 0 {
                yield TurnEvent::Unseen(unseen);
            }
            if decoder.closed() {
                break;
            }
        }
        let turn = decoder
            .finish()
            .ok_or_else(|| Error::Upstream(format!("{name}: stream ended before completion")))?;
        yield TurnEvent::Done(turn);
    }
    .boxed()
}

#[cfg(test)]
mod tests;
