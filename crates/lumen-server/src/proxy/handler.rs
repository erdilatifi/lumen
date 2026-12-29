use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use axum::Json;
use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use lumen_verify::check::check_exact;
use lumen_verify::format::{Options, PassageInput};
use lumen_verify::{Escalated, FORMAT, Limits, Report, VerifyError};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::time::timeout;

use super::counted::Counted;
use super::error::{ProxyError, REASON_HEADER, STATUS_HEADER, TRACE_HEADER};
use super::evidence::{self, Counts, Evidence, Provenance};
use super::retrieval::{self, Citation, NotFound};
use super::stream::{LENGTH_WARNING, Plan, event_stream, from_completion, relay as relay_live};
use super::upstream::{Opened, Reply};
use super::{
    ABSTENTION, BODY_LIMIT_BYTES, Mode, NO_EVIDENCE_LINE, NoEvidence, OnModelMismatch, ProxyState,
};

const KEPT: [&str; 2] = ["x-request-id", "retry-after"];

#[derive(Serialize)]
pub(super) struct Lumen {
    pub(super) status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) reason: Option<&'static str>,
    mode: &'static str,
    evidence: Counts,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) trace_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    collections: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) sources: Vec<Citation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<Report>,
    pub(super) warnings: Vec<String>,
}

impl Lumen {
    pub(super) fn new(
        mode: Mode,
        status: &'static str,
        reason: Option<&'static str>,
        evidence: Counts,
    ) -> Self {
        Self {
            status,
            reason,
            mode: mode.name(),
            evidence,
            trace_id: None,
            collections: Vec::new(),
            sources: Vec::new(),
            report: None,
            warnings: Vec::new(),
        }
    }

    pub(super) fn provenance(mut self, provenance: &Provenance, recorded: bool) -> Self {
        self.collections.clone_from(&provenance.collections);
        self.sources.clone_from(&provenance.citations);
        if recorded {
            self.trace_id.clone_from(&provenance.trace_id);
        }
        self
    }
}

pub async fn not_found(uri: Uri) -> ProxyError {
    ProxyError::UnsupportedRoute(uri.path().to_string())
}

pub async fn method_not_allowed(method: Method, uri: Uri) -> ProxyError {
    let allow = if matches!(uri.path(), "/v1/chat/completions" | "/v1/feedback") {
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

pub struct Inspection {
    pub evidence: Evidence,
    pub reason: Option<&'static str>,
}

pub fn inspect(body: &Value, rule: &evidence::Rule) -> Result<Inspection, ProxyError> {
    let evidence = gather(body, rule)?;
    let reason = pass_reason(body, &evidence.counts);
    Ok(Inspection { evidence, reason })
}

fn messages_of(body: &Value) -> Result<&Vec<Value>, ProxyError> {
    body.get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| ProxyError::InvalidRequest("`messages` must be an array".into()))
}

fn gather(body: &Value, rule: &evidence::Rule) -> Result<Evidence, ProxyError> {
    Ok(evidence::collect(messages_of(body)?, rule))
}

fn pass_reason(body: &Value, counts: &Counts) -> Option<&'static str> {
    let messages = body
        .get("messages")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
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

fn apply_model(state: &ProxyState, body: &mut Value) -> Result<Option<String>, ProxyError> {
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if let Some(pin) = &state.config.model {
        body["model"] = Value::String(pin.clone());
        let replaced = !model.is_empty() && model != *pin;
        return Ok(replaced
            .then(|| format!("request model {model} was replaced by the pinned model {pin}")));
    }
    let allowed = &state.config.allow_models;
    if allowed.is_empty() || allowed.contains(&model) {
        Ok(None)
    } else {
        Err(ProxyError::ModelNotAllowed(model))
    }
}

fn content_mut(completion: &mut Value) -> Option<&mut Value> {
    completion.pointer_mut("/choices/0/message/content")
}

pub(super) fn mark(
    headers: &mut HeaderMap,
    upstream: &HeaderMap,
    status: &'static str,
    reason: Option<&'static str>,
    trace: Option<&str>,
) {
    for name in KEPT {
        if let Some(v) = upstream.get(name) {
            headers.insert(name, v.clone());
        }
    }
    headers.insert(STATUS_HEADER, HeaderValue::from_static(status));
    if let Some(reason) = reason {
        headers.insert(REASON_HEADER, HeaderValue::from_static(reason));
    }
    if let Some(value) = trace.and_then(|t| HeaderValue::from_str(t).ok()) {
        headers.insert(TRACE_HEADER, value);
    }
}

fn respond(
    status: StatusCode,
    upstream: &HeaderMap,
    mut completion: Value,
    lumen: Lumen,
) -> Response {
    let (state, reason, trace) = (lumen.status, lumen.reason, lumen.trace_id.clone());
    if let (Some(object), Ok(field)) = (completion.as_object_mut(), serde_json::to_value(&lumen)) {
        object.insert("lumen".into(), field);
    }
    let mut response = (status, Json(completion)).into_response();
    mark(
        response.headers_mut(),
        upstream,
        state,
        reason,
        trace.as_deref(),
    );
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

struct Searched {
    note: Option<String>,
    nothing: Option<String>,
}

async fn search_knowledge(
    state: &ProxyState,
    headers: &HeaderMap,
    body: &mut Value,
    evidence: &mut Evidence,
) -> Result<Searched, ProxyError> {
    let wanted = retrieval::requested(headers, body)?;
    let collections = wanted.unwrap_or_else(|| state.config.retrieval.collections.clone());
    let none = Searched {
        note: None,
        nothing: None,
    };
    if collections.is_empty() {
        return Ok(none);
    }
    let engine = state
        .config
        .engine
        .as_ref()
        .ok_or(ProxyError::RetrievalOff)?;
    let messages = messages_of(body)?;
    let Some(question) = retrieval::question_of(messages, evidence.question.as_deref()) else {
        return Ok(none);
    };
    let found = retrieval::search(
        engine,
        &state.config.retrieval,
        &collections,
        &question,
        state.upstream.is_local(),
        state.config.upstream_timeout,
    )
    .await?;
    let n = found.passages.len();
    evidence.counts.retrieved = n;
    evidence.counts.passages += n;
    evidence.provenance.collections = found.searched.clone();
    evidence.provenance.collection_id = found.collection_id.clone();
    retrieval::inject(body, &found);
    evidence.passages.extend(found.passages);
    evidence.provenance.citations = found.citations;
    let note = found.nothing.as_ref().map(|why| {
        format!(
            "searched {} and found nothing relevant ({why})",
            found.searched.join(", ")
        )
    });
    Ok(Searched {
        note,
        nothing: found.nothing,
    })
}

fn abstain_not_found(
    state: &ProxyState,
    body: &Value,
    evidence: &Evidence,
    nothing: &str,
    notes: Vec<String>,
) -> (Value, Lumen) {
    let mut lumen = Lumen::new(
        state.config.mode,
        "abstained",
        Some(retrieval::NOT_FOUND_REASON),
        evidence.counts,
    )
    .provenance(&evidence.provenance, false);
    lumen.warnings = notes;
    let completion = json!({
        "id": "lumen-not-found",
        "object": "chat.completion",
        "created": lumen_core::now_ms() / 1000,
        "model": body.get("model").cloned().unwrap_or(Value::Null),
        "choices": [{
            "index": 0,
            "message": { "role": "assistant", "content": retrieval::not_found_message(nothing) },
            "finish_reason": "stop"
        }]
    });
    (completion, lumen)
}

async fn filter(state: &Arc<ProxyState>, request: Request) -> Result<Response, ProxyError> {
    let request_headers = request.headers().clone();
    let bytes = to_bytes(request.into_body(), BODY_LIMIT_BYTES)
        .await
        .map_err(|_| ProxyError::BodyTooLarge(BODY_LIMIT_BYTES))?;
    let mut body: Value = serde_json::from_slice(&bytes)
        .map_err(|e| ProxyError::InvalidRequest(format!("the body is not JSON: {e}")))?;
    let mut evidence = gather(&body, &state.config.evidence)?;
    let streaming = body.get("stream").and_then(Value::as_bool) == Some(true);
    let include_usage = body
        .pointer("/stream_options/include_usage")
        .and_then(Value::as_bool)
        == Some(true);
    let pinned = apply_model(state, &mut body)?;
    let admitted = state
        .admission
        .clone()
        .try_acquire_owned()
        .map_err(|_| ProxyError::Busy)?;
    let had_own_evidence = evidence.counts.passages > 0;
    let searched = search_knowledge(state, &request_headers, &mut body, &mut evidence).await?;
    let mut notes: Vec<String> = pinned.into_iter().collect();
    notes.extend(searched.note);
    if let Some(nothing) = &searched.nothing
        && !had_own_evidence
        && state.config.on_not_found == NotFound::Answer
    {
        let (completion, lumen) = abstain_not_found(state, &body, &evidence, nothing, notes);
        drop(admitted);
        if streaming {
            let events = from_completion(&completion, include_usage, &lumen);
            return Ok(event_stream(
                &HeaderMap::new(),
                lumen.status,
                lumen.reason,
                None,
                events,
            ));
        }
        return Ok(respond(
            StatusCode::OK,
            &HeaderMap::new(),
            completion,
            lumen,
        ));
    }
    let reason = pass_reason(&body, &evidence.counts);
    if reason == Some("no_evidence") && state.config.no_evidence == NoEvidence::Block {
        return Err(ProxyError::NoEvidence);
    }
    if evidence.counts.passages > 0 && state.config.capture.is_some() {
        evidence.provenance.trace_id = Some(lumen_store::new_id());
    }
    if streaming && (reason.is_some() || state.config.mode == Mode::Annotate) {
        let mut used = counted(state, &body);
        let live = match state.upstream.chat_stream(&body).await? {
            Opened::Done(reply) => {
                used.reply(reply.status, &reply.body);
                return Ok(unverified_raw(reply, "upstream_error"));
            }
            Opened::Live(live) => live,
        };
        let status = if reason.is_some() {
            "unverified"
        } else {
            "pending"
        };
        let headers = live.headers.clone();
        let trace = reason
            .is_none()
            .then(|| evidence.provenance.trace_id.clone())
            .flatten();
        let plan = Plan {
            reason,
            evidence,
            model: body.get("model").cloned().unwrap_or(Value::Null),
            warnings: notes,
        };
        let events = Body::from_stream(relay_live(state.clone(), live, admitted, plan, used));
        return Ok(event_stream(
            &headers,
            status,
            reason,
            trace.as_deref(),
            events,
        ));
    }
    if let Some(object) = body.as_object_mut() {
        object.insert("stream".into(), Value::Bool(false));
        object.remove("stream_options");
    }
    let mut used = counted(state, &body);
    let reply = state.upstream.chat(&body).await?;
    used.reply(reply.status, &reply.body);
    drop(used);
    if !reply.status.is_success() {
        return Ok(unverified_raw(reply, "upstream_error"));
    }
    let mut completion = parse(&reply)?;
    let mut lumen = settle(state, &mut completion, reason, evidence).await?;
    drop(admitted);
    lumen.warnings.splice(0..0, notes);
    if streaming {
        let events = from_completion(&completion, include_usage, &lumen);
        return Ok(event_stream(
            &reply.headers,
            lumen.status,
            lumen.reason,
            lumen.trace_id.as_deref(),
            events,
        ));
    }
    Ok(respond(reply.status, &reply.headers, completion, lumen))
}

fn counted(state: &ProxyState, body: &Value) -> Counted {
    Counted::start(state.config.usage.as_ref(), state.upstream.is_local(), body)
}

async fn settle(
    state: &ProxyState,
    completion: &mut Value,
    reason: Option<&'static str>,
    evidence: Evidence,
) -> Result<Lumen, ProxyError> {
    let mode = state.config.mode;
    let counts = evidence.counts;
    let provenance = evidence.provenance.clone();
    let truncated = completion
        .pointer("/choices/0/finish_reason")
        .is_some_and(|f| f == "length");
    let mut lumen = if let Some(reason) = reason {
        if reason == "no_evidence"
            && let Some(Value::String(content)) = content_mut(completion)
        {
            content.push_str(NO_EVIDENCE_LINE);
        }
        Lumen::new(mode, "unverified", Some(reason), counts).provenance(&provenance, false)
    } else {
        let message = completion.pointer("/choices/0/message");
        let tool_calls = message
            .and_then(|m| m.get("tool_calls"))
            .is_some_and(|t| t.as_array().is_some_and(|a| !a.is_empty()));
        let answer = message
            .and_then(|m| m.get("content"))
            .map(evidence::text)
            .unwrap_or_default();
        if tool_calls {
            Lumen::new(mode, "unverified", Some("tool_calls"), counts)
                .provenance(&provenance, false)
        } else if answer.trim().is_empty() {
            Lumen::new(mode, "unverified", Some("empty_answer"), counts)
                .provenance(&provenance, false)
        } else {
            let served = completion
                .get("model")
                .and_then(Value::as_str)
                .map(str::to_string);
            let verdict = judge(state, answer, evidence, served.as_deref(), true).await?;
            match (mode, content_mut(completion)) {
                (Mode::Filter, Some(content)) => {
                    if let Some(text) = verdict.text {
                        *content = Value::String(text);
                    }
                }
                (Mode::Annotate, Some(Value::String(content))) => {
                    content.push_str(verdict.notice.as_deref().unwrap_or_default());
                    content.push_str(&verdict.footer);
                }
                _ => {}
            }
            verdict.lumen
        }
    };
    if truncated {
        lumen.warnings.push(LENGTH_WARNING.into());
    }
    Ok(lumen)
}

pub(super) struct Verdict {
    pub(super) lumen: Lumen,
    pub(super) text: Option<String>,
    pub(super) notice: Option<String>,
    pub(super) footer: String,
}

type Checked = (Report, Vec<Escalated>, lumen_verify::Request);

pub(super) async fn judge(
    state: &ProxyState,
    answer: String,
    mut evidence: Evidence,
    served: Option<&str>,
    can_block: bool,
) -> Result<Verdict, ProxyError> {
    let mode = state.config.mode;
    let truncated = evidence::select(&mut evidence, &answer, Limits::default().max_passages);
    let counts = evidence.counts;
    let provenance = evidence.provenance.clone();
    let footer = match mode {
        Mode::Annotate => retrieval::footer(&provenance.citations),
        Mode::Filter => String::new(),
    };
    let unverified = |reason, warning: Option<&str>| {
        let mut lumen =
            Lumen::new(mode, "unverified", Some(reason), counts).provenance(&provenance, false);
        lumen.warnings.extend(truncated.clone());
        lumen.warnings.extend(warning.map(String::from));
        Verdict {
            lumen,
            text: None,
            notice: None,
            footer: String::new(),
        }
    };
    let (mut report, escalated, request) =
        match verify(state, answer, evidence.question, evidence.passages).await {
            Ok(checked) => checked,
            Err((reason, warning)) => return Ok(unverified(reason, warning)),
        };
    let mut warnings: Vec<String> = truncated.clone().into_iter().collect();
    let mut notice = None;
    if let Some(enforcer) = &state.config.enforcer {
        let uncertified = report.verified_text.clone();
        if let Err(e) = enforcer.apply(&mut report, None, lumen_core::now_ms()) {
            return Ok(unverified("verify_error", Some(e.kind())));
        }
        let generator = enforcer.certificate().generator.clone().unwrap_or_default();
        if let Some(served) = served.filter(|s| *s != generator) {
            let block = state.config.on_model_mismatch == OnModelMismatch::Block;
            if block && can_block {
                return Err(ProxyError::ModelMismatch {
                    served: served.into(),
                    generator,
                });
            }
            if block {
                warnings.push("block requested but text was already streamed".to_string());
            }
            warnings.push(format!(
                "upstream answered with model {served}; the certificate covers {generator}; release is provisional; pin the deployment with --model or re-issue the certificate, see {}#alias-change",
                lumen_core::TROUBLESHOOTING
            ));
            if let Some(info) = report.certificate.as_mut() {
                info.released = false;
            }
            report.verified_text = uncertified;
            notice = Some(format!(
                "\n\n[lumen: provisional, answered by {served}, the certificate covers {generator}]"
            ));
        }
    }
    let recorded = if let Some(capture) = &state.config.capture {
        let id = provenance
            .trace_id
            .clone()
            .unwrap_or_else(lumen_store::new_id);
        let _ = capture
            .record_traced(
                id,
                provenance.collection_id.clone(),
                "proxy",
                None,
                &request,
                &report,
                &escalated,
            )
            .await;
        true
    } else {
        false
    };
    let kept = report.verified_text.trim().to_string();
    let status = match (&notice, kept.is_empty()) {
        (Some(_), _) => "provisional",
        (None, true) => "abstained",
        (None, false) => "verified",
    };
    let mut text = if kept.is_empty() {
        ABSTENTION.to_string()
    } else {
        kept
    };
    text.push_str(notice.as_deref().unwrap_or_default());
    let mut lumen = Lumen {
        report: Some(report),
        ..Lumen::new(mode, status, None, counts).provenance(&provenance, recorded)
    };
    lumen.warnings = warnings;
    Ok(Verdict {
        lumen,
        text: Some(text),
        notice,
        footer,
    })
}

async fn verify(
    state: &ProxyState,
    answer: String,
    question: Option<String>,
    passages: Vec<PassageInput>,
) -> Result<Checked, (&'static str, Option<&'static str>)> {
    let deadline = state.config.upstream_timeout;
    let _permit = timeout(deadline, state.verify.clone().acquire_owned())
        .await
        .map_err(|_| ("verify_timeout", None))?
        .map_err(|_| ("verify_error", Some("verify/closed")))?;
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
            signals: None,
            assurance: state
                .config
                .assurance
                .clone()
                .or_else(|| checker.is_none().then(|| "exact".into())),
        },
    };
    let task = tokio::task::spawn_blocking(move || {
        let limits = Limits::default();
        let checked = match checker {
            Some(checker) => checker
                .check(&request, &limits)
                .map(|o| (o.report, o.escalated)),
            None => check_exact(&request, &limits).map(|report| (report, Vec::new())),
        };
        checked.map(|(report, escalated)| (report, escalated, request))
    });
    match timeout(deadline, task).await {
        Ok(Ok(Ok(checked))) => Ok(checked),
        Ok(Ok(Err(e @ VerifyError::TooLarge(_)))) => Err(("answer_too_large", Some(e.kind()))),
        Ok(Ok(Err(e))) => Err(("verify_error", Some(e.kind()))),
        Ok(Err(_)) => Err(("verify_error", Some("verify/panicked"))),
        Err(_) => Err(("verify_timeout", None)),
    }
}
