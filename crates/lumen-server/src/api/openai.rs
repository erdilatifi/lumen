use std::convert::Infallible;
use std::sync::Arc;

use axum::extract::State;
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use lumen_core::events::QueryEvent;
use lumen_core::now_ms;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReceiverStream;

use super::error::{ApiError, ApiResult};
use crate::access::Caller;
use crate::answer::AnswerRequest;
use crate::engine::Engine;
use crate::retrieve::RetrieveRequest;

#[derive(Deserialize)]
pub struct ChatBody {
    #[serde(default)]
    model: String,
    messages: Vec<ChatMessage>,
    #[serde(default)]
    stream: bool,
}

#[derive(Deserialize)]
struct ChatMessage {
    role: String,
    content: Value,
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

pub async fn models(
    State(e): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
) -> ApiResult<Json<Value>> {
    let data: Vec<Value> = e
        .readable_collections(&caller)?
        .into_iter()
        .map(|c| json!({ "id": format!("lumen/{}", c.name), "object": "model", "created": c.created_at / 1000, "owned_by": "lumen" }))
        .collect();
    Ok(Json(json!({ "object": "list", "data": data })))
}

fn sources_footer(events: &[QueryEvent]) -> String {
    let mut footer = String::new();
    for e in events {
        if let QueryEvent::Retrieval { sources, hits, .. } = e {
            for s in sources {
                let uri = hits
                    .iter()
                    .find(|h| s.chunk_ids.contains(&h.chunk.id))
                    .map(|h| h.document_uri.as_str())
                    .unwrap_or("");
                footer.push_str(&format!("\n[{}] {} ({}..{})", s.tag, uri, s.start, s.end));
            }
        }
    }
    if footer.is_empty() {
        footer
    } else {
        format!("\n\nSources:{footer}")
    }
}

pub async fn chat(
    State(e): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
    Json(body): Json<ChatBody>,
) -> ApiResult<Response> {
    let query = body
        .messages
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| text_of(&m.content))
        .unwrap_or_default();
    if query.trim().is_empty() {
        return Err(ApiError::bad_request("no user message"));
    }
    let collection = body
        .model
        .strip_prefix("lumen/")
        .filter(|c| !c.is_empty())
        .unwrap_or("docs")
        .to_string();
    e.readable(&caller, &collection)?;
    super::guard::admit(&e)?;
    let req = AnswerRequest {
        retrieve: RetrieveRequest {
            collection,
            query,
            ..Default::default()
        },
        ..Default::default()
    };
    let id = format!("chatcmpl-{}", lumen_store::new_id());
    let model = body.model.clone();
    let created = now_ms() / 1000;
    let rx = e.answer(req, "openai");
    if body.stream {
        let chunk = move |delta: Value, finish: Option<&str>| {
            json!({ "id": id, "object": "chat.completion.chunk", "created": created, "model": model,
                    "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] })
        };
        let mut events_seen: Vec<QueryEvent> = Vec::new();
        let stream = ReceiverStream::new(rx).filter_map(move |ev| {
            let out = match &ev {
                QueryEvent::Token { text } => Some(chunk(json!({ "content": text }), None)),
                QueryEvent::Done { trace_id, .. } => {
                    let footer = sources_footer(&events_seen);
                    let mut last = chunk(json!({ "content": footer }), Some("stop"));
                    last["lumen"] = json!({ "trace_id": trace_id });
                    Some(last)
                }
                _ => None,
            };
            events_seen.push(ev);
            out.map(|v| Ok::<_, Infallible>(Event::default().data(v.to_string())))
        });
        let done = tokio_stream::once(Ok(Event::default().data("[DONE]")));
        return Ok(Sse::new(stream.chain(done)).into_response());
    }
    let events: Vec<QueryEvent> = ReceiverStream::new(rx).collect().await;
    let mut answer = String::new();
    let mut abstain_message = None;
    let mut meta = json!({});
    for ev in &events {
        match ev {
            QueryEvent::Token { text } => answer.push_str(text),
            QueryEvent::Abstain { message, .. } => abstain_message = Some(message.clone()),
            QueryEvent::Done {
                trace_id,
                verified_answer,
                abstained,
                confidence,
                coverage,
                ..
            } => {
                if let Some(verified) = verified_answer {
                    answer = verified.clone();
                }
                meta = json!({ "trace_id": trace_id, "abstained": abstained, "confidence": confidence, "coverage": coverage });
            }
            QueryEvent::Error { message } => {
                return Err(ApiError::new(
                    axum::http::StatusCode::BAD_GATEWAY,
                    message.clone(),
                ));
            }
            _ => {}
        }
    }
    if let Some(message) = abstain_message {
        answer = message;
    }
    answer.push_str(&sources_footer(&events));
    Ok(Json(json!({
        "id": id, "object": "chat.completion", "created": created, "model": body.model,
        "choices": [{ "index": 0, "message": { "role": "assistant", "content": answer }, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 },
        "lumen": meta
    }))
    .into_response())
}
