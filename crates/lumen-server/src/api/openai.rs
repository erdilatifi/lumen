use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use lumen_core::events::{FinalAnswer, QueryEvent, final_answer};
use lumen_core::now_ms;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc::Receiver;
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::{Stream, StreamExt};

use super::error::{ApiError, ApiResult};
use crate::access::Caller;
use crate::answer::AnswerRequest;
use crate::engine::Engine;
use crate::retrieve::RetrieveRequest;

const KEEP_ALIVE: Duration = Duration::from_secs(15);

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
    let collection = collection_of(&body.model)?.to_string();
    let readable = e.readable(&caller, &collection)?;
    super::guard::admit(&e)?;
    let req = AnswerRequest {
        retrieve: RetrieveRequest {
            collection,
            query,
            ..Default::default()
        },
        ..Default::default()
    };
    e.require_model(&readable, &req).await?;
    let head = Head {
        id: format!("chatcmpl-{}", lumen_store::new_id()),
        model: body.model.clone(),
        created: now_ms() / 1000,
    };
    let rx = e.answer(req, "openai");
    if body.stream {
        return Ok(completion_stream(rx, head, KEEP_ALIVE).into_response());
    }
    let events: Vec<QueryEvent> = ReceiverStream::new(rx).collect().await;
    let answer =
        final_answer(&events).map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json(json!({
        "id": head.id, "object": "chat.completion", "created": head.created, "model": head.model,
        "choices": [{ "index": 0, "message": { "role": "assistant", "content": content(&answer, &events) }, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 },
        "lumen": meta(&events)
    }))
    .into_response())
}

fn collection_of(model: &str) -> ApiResult<&str> {
    match model.strip_prefix("lumen/") {
        Some(name) if !name.is_empty() => Ok(name),
        _ if model.is_empty() => Ok("docs"),
        _ => Err(ApiError::bad_request(format!(
            "unknown model `{model}`; name a collection as `lumen/<collection>`, listed by GET /v1/models"
        ))),
    }
}

struct Head {
    id: String,
    model: String,
    created: i64,
}

impl Head {
    fn chunk(&self, delta: Value, finish: Option<&str>) -> Value {
        json!({ "id": self.id, "object": "chat.completion.chunk", "created": self.created, "model": self.model,
                "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] })
    }
}

fn content(answer: &FinalAnswer, events: &[QueryEvent]) -> String {
    answer.display() + &sources_footer(events)
}

fn meta(events: &[QueryEvent]) -> Value {
    events
        .iter()
        .find_map(|ev| match ev {
            QueryEvent::Done {
                trace_id,
                status,
                abstained,
                confidence,
                coverage,
                ..
            } => Some(json!({ "trace_id": trace_id, "status": status, "abstained": abstained, "confidence": confidence, "coverage": coverage })),
            _ => None,
        })
        .unwrap_or_else(|| json!({}))
}

fn data(value: &Value) -> Result<Event, Infallible> {
    Ok(Event::default().data(value.to_string()))
}

fn completion_stream(
    mut rx: Receiver<QueryEvent>,
    head: Head,
    interval: Duration,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = async_stream::stream! {
        yield data(&head.chunk(json!({ "role": "assistant" }), None));
        let mut events = Vec::new();
        while let Some(event) = rx.recv().await {
            let end = matches!(event, QueryEvent::Done { .. } | QueryEvent::Error { .. });
            events.push(event);
            if end {
                break;
            }
        }
        match final_answer(&events) {
            Ok(answer) => {
                yield data(&head.chunk(json!({ "content": content(&answer, &events) }), None));
                let mut stop = head.chunk(json!({}), Some("stop"));
                stop["lumen"] = meta(&events);
                yield data(&stop);
                yield Ok(Event::default().data("[DONE]"));
            }
            Err(e) => {
                yield data(&json!({ "error": { "message": e.to_string(), "type": "server_error" } }));
            }
        }
    };
    Sse::new(stream).keep_alive(KeepAlive::new().interval(interval))
}

#[cfg(test)]
mod tests {
    use lumen_core::events::{AnswerStatus, PROVISIONAL_PREFIX, StageTimings};
    use tokio::sync::mpsc;

    use super::*;

    fn head() -> Head {
        Head {
            id: "chatcmpl-1".into(),
            model: "lumen/docs".into(),
            created: 1,
        }
    }

    fn done(status: AnswerStatus) -> QueryEvent {
        QueryEvent::Done {
            trace_id: "t1".into(),
            answer: "Draft [S1].".into(),
            verified_answer: (status == AnswerStatus::Verified).then(|| "Draft [S1].".into()),
            abstained: false,
            confidence: 0.8,
            coverage: Some(1.0),
            relevance: None,
            generator: "mock".into(),
            timings: StageTimings::default(),
            status,
            error: None,
            support: None,
            completeness: None,
            reader: None,
            dropped: Vec::new(),
            repairs: Vec::new(),
        }
    }

    async fn frames(events: Vec<QueryEvent>, delay: Duration, interval: Duration) -> Vec<String> {
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            for event in events {
                let _ = tx.send(event).await;
            }
        });
        let body = completion_stream(rx, head(), interval)
            .into_response()
            .into_body();
        let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec())
            .unwrap()
            .split("\n\n")
            .filter(|f| !f.is_empty())
            .map(String::from)
            .collect()
    }

    #[tokio::test]
    async fn a_provisional_answer_is_sent_once_with_its_prefix_and_status() {
        let out = frames(
            vec![done(AnswerStatus::Provisional)],
            Duration::ZERO,
            KEEP_ALIVE,
        )
        .await;
        assert!(out[0].contains(r#""role":"assistant""#));
        assert!(out[1].contains(PROVISIONAL_PREFIX));
        assert!(out[2].contains(r#""status":"provisional""#));
        assert!(out[2].contains(r#""finish_reason":"stop""#));
        assert_eq!(out.last().unwrap(), "data: [DONE]");
    }

    #[tokio::test]
    async fn an_error_ends_the_stream_without_done() {
        let error = QueryEvent::Error {
            message: "stream ended before completion".into(),
        };
        let out = frames(
            vec![error, done(AnswerStatus::Verified)],
            Duration::ZERO,
            KEEP_ALIVE,
        )
        .await;
        assert_eq!(out.len(), 2);
        assert!(out[1].contains(r#""type":"server_error""#));
        assert!(out[1].contains("stream ended before completion"));
    }

    #[tokio::test]
    async fn a_closed_channel_without_done_is_an_error() {
        let out = frames(vec![], Duration::ZERO, KEEP_ALIVE).await;
        assert!(out.last().unwrap().contains("server_error"));
        assert!(!out.iter().any(|f| f.contains("[DONE]")));
    }

    #[tokio::test]
    async fn a_slow_answer_gets_keep_alives_before_the_content() {
        let out = frames(
            vec![done(AnswerStatus::Verified)],
            Duration::from_millis(300),
            Duration::from_millis(50),
        )
        .await;
        let keep_alive = out.iter().position(|f| f == ":").unwrap();
        let answer = out.iter().position(|f| f.contains(r#""content""#)).unwrap();
        assert!(keep_alive < answer);
    }
}
