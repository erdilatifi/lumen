use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use axum::Json;
use axum::body::to_bytes;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use lumen_verify::check::check_exact;
use lumen_verify::format::{Options, PassageInput};
use lumen_verify::{FORMAT, Limits, Report};
use serde::Serialize;
use serde_json::Value;
use tokio::time::timeout;

use super::error::{ProxyError, REASON_HEADER, STATUS_HEADER};
use super::evidence::{self, Counts};
use super::upstream::Reply;
use super::{ABSTENTION, BODY_LIMIT_BYTES, NO_EVIDENCE_LINE, NoEvidence, ProxyState};

const KEPT: [&str; 2] = ["x-request-id", "retry-after"];

#[derive(Serialize)]
struct Lumen {
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
    mode: &'static str,
    evidence: Counts,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<Report>,
    warnings: Vec<String>,
}

impl Lumen {
    fn new(status: &'static str, reason: Option<&'static str>, evidence: Counts) -> Self {
        Self {
            status,
            reason,
            mode: "filter",
            evidence,
            report: None,
            warnings: Vec::new(),
        }
    }
}

pub async fn not_found(uri: Uri) -> ProxyError {
    ProxyError::UnsupportedRoute(uri.path().to_string())
}

pub async fn method_not_allowed(method: Method, uri: Uri) -> ProxyError {
    let allow = if uri.path() == "/v1/chat/completions" {
        "POST"
    } else {
        "GET"
    };
    ProxyError::MethodNotAllowed {
        path: format!("{method} {}", uri.path()),
        allow,
    }
}

pub async fn models(State(state): State<Arc<ProxyState>>) -> Response {
    let started = Instant::now();
    let response = match state.upstream.models().await {
        Ok(reply) => relay(reply),
        Err(e) => e.into_response(),
    };
    log(&state, "/v1/models", &response, started);
    response
}

pub async fn chat(State(state): State<Arc<ProxyState>>, request: Request) -> Response {
    let started = Instant::now();
    let response = filter(&state, request)
        .await
        .unwrap_or_else(IntoResponse::into_response);
    log(&state, "/v1/chat/completions", &response, started);
    response
}

fn log(state: &ProxyState, route: &str, response: &Response, started: Instant) {
    let header = |name| {
        response
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("-")
            .to_string()
    };
    tracing::info!(
        route,
        http = response.status().as_u16(),
        lumen = header(STATUS_HEADER),
        reason = header(REASON_HEADER),
        ms = started.elapsed().as_millis() as u64,
        upstream = %state.upstream.origin(),
        "proxy request"
    );
}

fn relay(reply: Reply) -> Response {
    let mut response = (reply.status, reply.body).into_response();
    response.headers_mut().extend(reply.headers);
    response
}

fn pass_reason(body: &Value, messages: &[Value], counts: &Counts) -> Option<&'static str> {
    let has_image = |m: &Value| {
        m.get("content")
            .and_then(Value::as_array)
            .is_some_and(|parts| {
                parts
                    .iter()
                    .any(|p| p.get("type").and_then(Value::as_str) == Some("image_url"))
            })
    };
    if body
        .get("tool_choice")
        .is_some_and(|c| c.is_object() || *c == "required")
    {
        Some("tool_calls")
    } else if body
        .pointer("/response_format/type")
        .and_then(Value::as_str)
        .is_some_and(|t| t != "text")
    {
        Some("structured_output")
    } else if body.get("n").and_then(Value::as_u64).is_some_and(|n| n > 1) {
        Some("n_gt_1")
    } else if messages.iter().any(has_image) {
        Some("images")
    } else if counts.passages == 0 {
        Some("no_evidence")
    } else {
        None
    }
}

fn apply_model(state: &ProxyState, body: &mut Value) -> Result<(), ProxyError> {
    if let Some(pin) = &state.config.model {
        body["model"] = Value::String(pin.clone());
        return Ok(());
    }
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let allowed = &state.config.allow_models;
    if allowed.is_empty() || allowed.iter().any(|m| m == model) {
        Ok(())
    } else {
        Err(ProxyError::ModelNotAllowed(model.into()))
    }
}

fn content_mut(completion: &mut Value) -> Option<&mut Value> {
    completion.pointer_mut("/choices/0/message/content")
}

fn respond(
    status: StatusCode,
    upstream: &HeaderMap,
    mut completion: Value,
    lumen: Lumen,
) -> Response {
    let (state, reason) = (lumen.status, lumen.reason);
    if let (Some(object), Ok(field)) = (completion.as_object_mut(), serde_json::to_value(&lumen)) {
        object.insert("lumen".into(), field);
    }
    let mut response = (status, Json(completion)).into_response();
    let headers = response.headers_mut();
    for name in KEPT {
        if let Some(v) = upstream.get(name) {
            headers.insert(name, v.clone());
        }
    }
    headers.insert(STATUS_HEADER, HeaderValue::from_static(state));
    if let Some(reason) = reason {
        headers.insert(REASON_HEADER, HeaderValue::from_static(reason));
    }
    response
}

fn unverified_raw(reply: Reply, reason: &'static str) -> Response {
    let mut response = relay(reply);
    let headers = response.headers_mut();
    headers.insert(STATUS_HEADER, HeaderValue::from_static("unverified"));
    headers.insert(REASON_HEADER, HeaderValue::from_static(reason));
    response
}

fn parse(reply: &Reply) -> Result<Value, ProxyError> {
    serde_json::from_slice(&reply.body)
        .map_err(|_| ProxyError::Upstream("the upstream reply is not JSON".into()))
}

async fn filter(state: &ProxyState, request: Request) -> Result<Response, ProxyError> {
    let bytes = to_bytes(request.into_body(), BODY_LIMIT_BYTES)
        .await
        .map_err(|_| ProxyError::BodyTooLarge(BODY_LIMIT_BYTES))?;
    let mut body: Value = serde_json::from_slice(&bytes)
        .map_err(|e| ProxyError::InvalidRequest(format!("the body is not JSON: {e}")))?;
    let messages = body
        .get("messages")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| ProxyError::InvalidRequest("`messages` must be an array".into()))?;
    if body.get("stream").and_then(Value::as_bool) == Some(true) {
        return Err(ProxyError::StreamingUnsupported);
    }
    apply_model(state, &mut body)?;
    let evidence = evidence::collect(&messages);
    let counts = evidence.counts;
    let reason = pass_reason(&body, &messages, &counts);
    if reason == Some("no_evidence") && state.config.no_evidence == NoEvidence::Block {
        return Err(ProxyError::NoEvidence);
    }
    let _admitted = state
        .admission
        .clone()
        .try_acquire_owned()
        .map_err(|_| ProxyError::Busy)?;
    if let Some(object) = body.as_object_mut() {
        object.insert("stream".into(), Value::Bool(false));
        object.remove("stream_options");
    }
    let reply = state.upstream.chat(&body).await?;
    if !reply.status.is_success() {
        return Ok(unverified_raw(reply, "upstream_error"));
    }
    let mut completion = parse(&reply)?;
    if let Some(reason) = reason {
        if reason == "no_evidence"
            && let Some(Value::String(content)) = content_mut(&mut completion)
        {
            content.push_str(NO_EVIDENCE_LINE);
        }
        let lumen = Lumen::new("unverified", Some(reason), counts);
        return Ok(respond(reply.status, &reply.headers, completion, lumen));
    }
    let message = completion.pointer("/choices/0/message");
    let tool_calls = message
        .and_then(|m| m.get("tool_calls"))
        .is_some_and(|t| t.as_array().is_some_and(|a| !a.is_empty()));
    let answer = message
        .and_then(|m| m.get("content"))
        .map(evidence::text)
        .unwrap_or_default();
    let early = if tool_calls {
        Some("tool_calls")
    } else if answer.trim().is_empty() {
        Some("empty_answer")
    } else {
        None
    };
    if let Some(reason) = early {
        let lumen = Lumen::new("unverified", Some(reason), counts);
        return Ok(respond(reply.status, &reply.headers, completion, lumen));
    }
    let lumen = match verify(state, answer, evidence.question, evidence.passages).await {
        Ok(report) => {
            let kept = report.verified_text.trim().to_string();
            let (status, text) = if kept.is_empty() {
                ("abstained", ABSTENTION.to_string())
            } else {
                ("verified", kept)
            };
            if let Some(content) = content_mut(&mut completion) {
                *content = Value::String(text);
            }
            Lumen {
                report: Some(report),
                ..Lumen::new(status, None, counts)
            }
        }
        Err(reason) => Lumen::new("unverified", Some(reason), counts),
    };
    Ok(respond(reply.status, &reply.headers, completion, lumen))
}

async fn verify(
    state: &ProxyState,
    answer: String,
    question: Option<String>,
    passages: Vec<PassageInput>,
) -> Result<Report, &'static str> {
    let deadline = state.config.upstream_timeout;
    let _permit = timeout(deadline, state.verify.clone().acquire_owned())
        .await
        .map_err(|_| "verify_timeout")?
        .map_err(|_| "verify_error")?;
    state.verified.fetch_add(1, Ordering::Relaxed);
    let checker = state.checker.clone();
    let request = lumen_verify::Request {
        format: FORMAT.into(),
        id: None,
        question,
        answer,
        passages,
        answer_sentences: None,
        citations: Vec::new(),
        options: Options {
            mode: None,
            language: None,
            assurance: checker.is_none().then(|| "exact".into()),
        },
    };
    let task = tokio::task::spawn_blocking(move || {
        let limits = Limits::default();
        match checker {
            Some(checker) => checker.check(&request, &limits).map(|o| o.report),
            None => check_exact(&request, &limits),
        }
    });
    match timeout(deadline, task).await {
        Ok(Ok(Ok(report))) => Ok(report),
        Ok(_) => Err("verify_error"),
        Err(_) => Err("verify_timeout"),
    }
}
