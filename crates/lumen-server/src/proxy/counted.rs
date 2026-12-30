use std::sync::Arc;

use axum::http::StatusCode;
use lumen_core::now_ms;
use lumen_llm::estimated_tokens;
use lumen_store::{LOCAL_WORKSPACE, NewUsage, Store};
use serde_json::Value;

pub(super) struct Counted {
    open: Option<(Arc<Store>, i64)>,
    record: NewUsage,
    received: usize,
    told: (Option<u64>, Option<u64>),
    ended: bool,
    refused: bool,
}

impl Counted {
    pub(super) fn start(store: Option<&Arc<Store>>, local: bool, body: &Value) -> Self {
        let asked = body["messages"].to_string().len() + body["tools"].to_string().len();
        let record = NewUsage {
            provider: "proxy".into(),
            model: body["model"].as_str().unwrap_or("unnamed").into(),
            input_tokens: Some(estimated_tokens(asked)),
            output_tokens: body["max_tokens"]
                .as_u64()
                .or_else(|| body["max_completion_tokens"].as_u64()),
            cost_usd: local.then_some(0.0),
            estimated: !local,
            ..NewUsage::default()
        };
        let open =
            store.and_then(
                |store| match store.record_usage(LOCAL_WORKSPACE, &record, now_ms()) {
                    Ok(row) => Some((store.clone(), row)),
                    Err(error) => {
                        tracing::warn!(%error, "the use of a model could not be recorded");
                        None
                    }
                },
            );
        Self {
            open,
            record,
            received: 0,
            told: (None, None),
            ended: false,
            refused: false,
        }
    }

    pub(super) fn reply(&mut self, status: StatusCode, body: &[u8]) {
        self.refused = status.is_client_error();
        if status.is_success() {
            self.heard(body);
        }
    }

    pub(super) fn heard(&mut self, data: &[u8]) {
        let Ok(value) = serde_json::from_slice::<Value>(data) else {
            return;
        };
        let usage = &value["usage"];
        self.told.0 = usage["prompt_tokens"].as_u64().or(self.told.0);
        self.told.1 = usage["completion_tokens"].as_u64().or(self.told.1);
        for choice in value["choices"].as_array().into_iter().flatten() {
            let said = [&choice["delta"]["content"], &choice["message"]["content"]];
            self.received += said
                .iter()
                .filter_map(|content| content.as_str())
                .map(str::len)
                .sum::<usize>();
            self.ended |= !choice["finish_reason"].is_null();
        }
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        let Some((store, row)) = self.open.take() else {
            return;
        };
        let local = self.record.cost_usd.is_some();
        let counted = self.ended && self.told.0.is_some() && self.told.1.is_some();
        let settled = if self.refused {
            NewUsage {
                input_tokens: Some(0),
                output_tokens: Some(0),
                cost_usd: Some(0.0),
                counted: true,
                estimated: false,
                ..self.record.clone()
            }
        } else {
            NewUsage {
                input_tokens: self.told.0.or(self.record.input_tokens),
                output_tokens: self.told.1.or(Some(estimated_tokens(self.received))),
                counted,
                estimated: !local && !counted,
                ..self.record.clone()
            }
        };
        if let Err(error) = store.settle_usage(LOCAL_WORKSPACE, row, &settled) {
            tracing::warn!(%error, "the use of a model could not be recorded");
        }
    }
}
