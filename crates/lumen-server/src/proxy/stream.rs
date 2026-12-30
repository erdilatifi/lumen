use std::convert::Infallible;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::Response;
use futures::Stream;
use serde_json::{Map, Value, json};
use tokio::sync::OwnedSemaphorePermit;

use super::counted::Counted;
use super::error::ProxyError;
use super::evidence::Evidence;
use super::handler::{Lumen, judge, mark};
use super::sse::Parser;
use super::upstream::Live;
use super::{NO_EVIDENCE_LINE, ProxyState};

const DONE: &[u8] = b"data: [DONE]\n\n";
pub const LENGTH_WARNING: &str =
    "upstream stopped at its length limit; the last sentence may be cut";
const CUT_WARNING: &str = "the upstream stream ended before [DONE] without a finish reason; the answer may be cut and is unverified; check the upstream logs and retry";
const ERROR_EVENT_WARNING: &str = "the upstream sent an error or unreadable event mid-stream; the answer is incomplete and unverified; check the upstream logs and retry";

pub(super) struct Plan {
    pub(super) reason: Option<&'static str>,
    pub(super) evidence: Evidence,
    pub(super) model: Value,
    pub(super) warnings: Vec<String>,
}

pub(super) fn event_stream(
    upstream: &HeaderMap,
    status: &'static str,
    reason: Option<&'static str>,
    trace: Option<&str>,
    body: Body,
) -> Response {
    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    mark(headers, upstream, status, reason, trace);
    response
}

pub(super) fn from_completion(completion: &Value, include_usage: bool, lumen: &Lumen) -> Body {
    let base = envelope(completion, &Value::Null);
    let choice = completion.pointer("/choices/0");
    let message = choice.and_then(|c| c.get("message"));
    let content = message
        .and_then(|m| m.get("content"))
        .cloned()
        .unwrap_or(Value::Null);
    let delta = |delta: Value, finish: Value| {
        chunk(
            &base,
            json!([{"index": 0, "delta": delta, "finish_reason": finish}]),
        )
    };
    let mut frames = vec![frame(&delta(
        json!({"role": "assistant", "content": content}),
        Value::Null,
    ))];
    if let Some(calls) = message
        .and_then(|m| m.get("tool_calls"))
        .and_then(Value::as_array)
        .filter(|calls| !calls.is_empty())
    {
        let indexed: Vec<Value> = calls
            .iter()
            .enumerate()
            .map(|(i, call)| {
                let mut call = call.clone();
                if let Some(object) = call.as_object_mut() {
                    object.insert("index".into(), i.into());
                }
                call
            })
            .collect();
        frames.push(frame(&delta(json!({"tool_calls": indexed}), Value::Null)));
    }
    let finish = choice
        .and_then(|c| c.get("finish_reason"))
        .cloned()
        .unwrap_or_else(|| "stop".into());
    frames.push(frame(&delta(json!({}), finish)));
    if include_usage && let Some(usage) = completion.get("usage") {
        frames.push(frame(&usage_chunk(&base, usage.clone())));
    }
    frames.push(frame(&lumen_chunk(&base, lumen)));
    frames.push(Bytes::from_static(DONE));
    Body::from(frames.concat())
}

pub(super) fn relay(
    state: Arc<ProxyState>,
    mut live: Live,
    admitted: OwnedSemaphorePermit,
    plan: Plan,
    mut used: Counted,
) -> impl Stream<Item = Result<Bytes, Infallible>> + Send + 'static {
    async_stream::stream! {
        let _admitted = admitted;
        let mut parser = Parser::default();
        let mut tail = Tail::default();
        let mut failure = None;
        while failure.is_none() && !parser.done() {
            match state.upstream.next_chunk(&mut live).await {
                Ok(Some(bytes)) => {
                    for data in parser.feed(&bytes) {
                        let data = state.upstream.scrub(Bytes::from(data));
                        used.heard(&data);
                        match tail.absorb(&String::from_utf8_lossy(&data), &plan.model) {
                            Ok(Some(event)) => yield Ok(frame(&event)),
                            Ok(None) => {}
                            Err(reason) => {
                                tail.warn(ERROR_EVENT_WARNING);
                                failure = Some(reason);
                                break;
                            }
                        }
                    }
                }
                Ok(None) => {
                    if tail.finish.is_empty() {
                        tail.warn(CUT_WARNING);
                        failure = Some("upstream_cut");
                    }
                    break;
                }
                Err(e) => {
                    tail.warnings.push(e.to_string());
                    failure = Some(failed(&e));
                }
            }
        }
        for frame in tail.close(&state, plan, failure).await {
            yield Ok(frame);
        }
    }
}

fn failed(e: &ProxyError) -> &'static str {
    match e {
        ProxyError::UpstreamTooLarge(_) => "upstream_too_large",
        ProxyError::UpstreamTimeout(_) => "upstream_timeout",
        _ => "upstream_error",
    }
}

fn frame(value: &Value) -> Bytes {
    Bytes::from(format!("data: {value}\n\n"))
}

fn envelope(source: &Value, model: &Value) -> Map<String, Value> {
    let field = |name: &str, fallback: Value| source.get(name).cloned().unwrap_or(fallback);
    let mut out = Map::new();
    out.insert("id".into(), field("id", "lumen".into()));
    out.insert("object".into(), "chat.completion.chunk".into());
    out.insert("created".into(), field("created", 0.into()));
    out.insert("model".into(), field("model", model.clone()));
    out
}

fn chunk(base: &Map<String, Value>, choices: Value) -> Value {
    let mut out = base.clone();
    out.insert("choices".into(), choices);
    Value::Object(out)
}

fn usage_chunk(base: &Map<String, Value>, usage: Value) -> Value {
    let mut out = chunk(base, json!([]));
    out["usage"] = usage;
    out
}

fn lumen_chunk(base: &Map<String, Value>, lumen: &Lumen) -> Value {
    let mut out = chunk(base, json!([]));
    out["lumen"] = serde_json::to_value(lumen).unwrap_or_default();
    out
}

#[derive(Default)]
struct Tail {
    base: Option<Map<String, Value>>,
    finish: Vec<Value>,
    usage: Option<Value>,
    answer: String,
    reason: Option<&'static str>,
    warnings: Vec<String>,
}

impl Tail {
    fn warn(&mut self, warning: &str) {
        self.warnings.push(format!(
            "{warning}, see {}#stream-cut",
            lumen_core::TROUBLESHOOTING
        ));
    }

    fn absorb(&mut self, data: &str, model: &Value) -> Result<Option<Value>, &'static str> {
        let mut event: Value = serde_json::from_str(data).map_err(|_| "upstream_error")?;
        if event.get("error").is_some_and(|e| !e.is_null()) {
            return Err("upstream_error");
        }
        let base = self
            .base
            .get_or_insert_with(|| envelope(&event, model))
            .clone();
        let usage = event
            .as_object_mut()
            .and_then(|o| o.remove("usage"))
            .filter(|u| !u.is_null());
        let held_usage = usage.is_some();
        if let Some(usage) = usage {
            self.usage = Some(usage_chunk(&base, usage));
        }
        let Some(choices) = event.get_mut("choices").and_then(Value::as_array_mut) else {
            return Ok((!held_usage).then_some(event));
        };
        let had = choices.len();
        let mut finishing = Vec::new();
        choices.retain_mut(|choice| {
            let delta = choice.get("delta");
            if let Some(text) = delta.and_then(|d| d.get("content")).and_then(Value::as_str) {
                self.answer.push_str(text);
            }
            if delta
                .and_then(|d| d.get("tool_calls"))
                .is_some_and(|t| !t.is_null())
            {
                self.reason.get_or_insert("tool_calls");
            }
            let carries = delta
                .and_then(Value::as_object)
                .is_some_and(|d| d.values().any(|v| !v.is_null()));
            let finish = choice
                .get_mut("finish_reason")
                .map(Value::take)
                .filter(|f| !f.is_null());
            let Some(finish) = finish else {
                return true;
            };
            if finish == "length" {
                self.warnings.push(LENGTH_WARNING.into());
            }
            let index = choice.get("index").cloned().unwrap_or_else(|| 0.into());
            finishing.push(json!({"index": index, "delta": {}, "finish_reason": finish}));
            carries
        });
        if !finishing.is_empty() {
            self.finish.push(chunk(&base, Value::Array(finishing)));
        }
        let emptied = choices.is_empty() && (had > 0 || held_usage);
        Ok((!emptied).then_some(event))
    }

    async fn close(
        mut self,
        state: &ProxyState,
        plan: Plan,
        failure: Option<&'static str>,
    ) -> Vec<Bytes> {
        let base = self
            .base
            .take()
            .unwrap_or_else(|| envelope(&Value::Null, &plan.model));
        let mode = state.config.mode;
        let counts = plan.evidence.counts;
        let early = self
            .reason
            .or_else(|| self.answer.trim().is_empty().then_some("empty_answer"));
        let provenance = plan.evidence.provenance.clone();
        let unverified = |reason| {
            Some(
                Lumen::new(mode, "unverified", Some(reason), counts).provenance(&provenance, false),
            )
        };
        let served = base
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_string);
        let (lumen, notice, footer) = match (failure, plan.reason, early) {
            (Some(reason), _, _) | (None, None, Some(reason)) => {
                (unverified(reason), None, String::new())
            }
            (None, Some(_), _) => (None, None, String::new()),
            (None, None, None) => {
                match judge(state, self.answer, plan.evidence, served.as_deref(), false).await {
                    Ok(verdict) => (Some(verdict.lumen), verdict.notice, verdict.footer),
                    Err(_) => (unverified("verify_error"), None, String::new()),
                }
            }
        };
        let mut frames = Vec::new();
        let no_evidence = (failure.is_none() && plan.reason == Some("no_evidence"))
            .then(|| NO_EVIDENCE_LINE.to_string());
        let footer = Some(footer).filter(|f| !f.is_empty());
        for line in no_evidence.into_iter().chain(notice).chain(footer) {
            let delta = json!([{"index": 0, "delta": {"content": line}, "finish_reason": null}]);
            frames.push(frame(&chunk(&base, delta)));
        }
        frames.extend(self.finish.iter().chain(&self.usage).map(frame));
        if let Some(mut lumen) = lumen {
            let mut warnings = plan.warnings;
            warnings.append(&mut lumen.warnings);
            warnings.append(&mut self.warnings);
            lumen.warnings = warnings;
            frames.push(frame(&lumen_chunk(&base, &lumen)));
        }
        frames.push(Bytes::from_static(DONE));
        frames
    }
}
