use futures::stream::{BoxStream, StreamExt};
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result};
use zeroize::Zeroizing;

use super::{ChatRequest, LineStream, LlmClient, hide_key};
use crate::content::{Tools, TurnEvent};
use crate::decode::Decoder;
use crate::meter::Tally;
use crate::wire::ProviderKind;

pub type TurnStream = BoxStream<'static, Result<TurnEvent>>;

pub struct TurnGeneration {
    pub events: TurnStream,
    pub provider: String,
    pub name: String,
    pub model: String,
}

impl TurnGeneration {
    pub fn label(&self) -> String {
        format!("{}/{}", self.name, self.model)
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
        let p = self
            .choose(provider, policy, request.model.as_deref())
            .await?;
        let model = request.model.as_ref().unwrap_or(&p.config.model);
        let kind = p.config.kind;
        let body = p.config.fitted(kind.turn_body(model, &request, tools)?);
        let (lines, tally) = self.open(&p, &p.http, model, &request, body).await?;
        Ok(TurnGeneration {
            events: events(kind, p.config.name.clone(), p.api_key.clone(), lines, tally),
            provider: p.id.clone(),
            name: p.config.name.clone(),
            model: model.clone(),
        })
    }
}

fn events(
    kind: ProviderKind,
    name: String,
    key: Option<Zeroizing<String>>,
    mut lines: LineStream,
    mut tally: Option<Tally>,
) -> TurnStream {
    async_stream::try_stream! {
        let mut decoder = Decoder::new(kind);
        while let Some(line) = lines.next().await {
            let text = decoder
                .line(&line?)
                .map_err(|message| Error::Upstream(format!("{name}: {}", hide_key(&message, key.as_ref().map(|k| k.as_str())))))?;
            if let Some(tally) = tally.as_mut() {
                tally.usage = decoder.usage();
            }
            let unseen = decoder.take_unseen();
            if let Some(tally) = tally.as_mut() {
                tally.received += text.as_ref().map_or(0, String::len) + unseen;
            }
            if let Some(text) = text {
                yield TurnEvent::Text(text);
            }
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
        if let Some(tally) = tally.as_mut() {
            tally.ended = true;
        }
        yield TurnEvent::Done(turn);
    }
    .boxed()
}

#[cfg(test)]
mod tests;
