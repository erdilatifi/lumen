use std::sync::Arc;

use lumen_core::Result;

use crate::client::ChatRequest;
use crate::content::{Content, Part, Usage};
use crate::wire::ProviderKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub connection: Option<String>,
    pub provider: ProviderKind,
    pub name: String,
    pub model: String,
    pub local: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Counted(Usage),
    Estimated(Usage),
    Refused,
}

pub trait Meter: Send + Sync {
    fn start(&self, call: &Call, most: Usage) -> Result<i64>;

    fn settle(&self, call: &Call, row: i64, outcome: Outcome);
}

const BYTES_PER_TOKEN: usize = 3;
const TOKENS_PER_IMAGE: u64 = 1_600;

pub fn estimated_tokens(bytes: usize) -> u64 {
    bytes.div_ceil(BYTES_PER_TOKEN) as u64
}

pub(crate) fn input_estimate(request: &ChatRequest, tools: usize) -> u64 {
    let (mut bytes, mut images) = (tools, 0);
    for message in &request.messages {
        match &message.content {
            Content::Text(text) => bytes += text.len(),
            Content::Parts(parts) => {
                for part in parts {
                    match part {
                        Part::Image { .. } => images += 1,
                        other => bytes += serde_json::json!(other).to_string().len(),
                    }
                }
            }
        }
    }
    estimated_tokens(bytes) + images * TOKENS_PER_IMAGE
}

pub(crate) struct Tally {
    meter: Arc<dyn Meter>,
    call: Call,
    row: i64,
    input_estimate: u64,
    pub(crate) received: usize,
    pub(crate) usage: Usage,
    pub(crate) ended: bool,
    refused: bool,
}

impl Tally {
    pub(crate) fn start(
        meter: Arc<dyn Meter>,
        call: Call,
        input_estimate: u64,
        max_tokens: u32,
    ) -> Result<Self> {
        let most = Usage {
            input: Some(input_estimate),
            output: Some(max_tokens.into()),
            cache_write: false,
        };
        let row = meter.start(&call, most)?;
        Ok(Self {
            meter,
            call,
            row,
            input_estimate,
            received: 0,
            usage: Usage::default(),
            ended: false,
            refused: false,
        })
    }

    pub(crate) fn refused(mut self) {
        self.refused = true;
    }

    fn outcome(&self) -> Outcome {
        let usage = self.usage;
        match (usage.input, usage.output) {
            _ if self.refused => Outcome::Refused,
            (Some(_), Some(_)) if self.ended => Outcome::Counted(usage),
            _ => Outcome::Estimated(Usage {
                input: usage.input.or(Some(self.input_estimate)),
                output: Some(
                    usage
                        .output
                        .unwrap_or(0)
                        .max(estimated_tokens(self.received)),
                ),
                ..usage
            }),
        }
    }
}

impl Drop for Tally {
    fn drop(&mut self) {
        self.meter.settle(&self.call, self.row, self.outcome());
    }
}
