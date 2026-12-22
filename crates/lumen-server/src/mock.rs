use std::convert::Infallible;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lumen_core::pack::Source;
use serde_json::{Value, json};

use crate::verify::extractive_answer;

#[derive(Clone, Default)]
pub struct MockOptions {
    pub fail_every: Option<u64>,
    pub delay_ms: u64,
    pub reply: Option<String>,
    pub fail_after: Option<usize>,
    pub drop_after: Option<usize>,
    pub generation_ms: u64,
    pub reply_model: Option<String>,
    pub append: Option<String>,
    pub calls: Vec<(String, String)>,
}

const PIECE: usize = 4;

pub struct MockState {
    options: MockOptions,
    calls: AtomicU64,
    authorization: Mutex<Vec<String>>,
}

pub fn router(options: MockOptions) -> Router {
    let state = Arc::new(MockState {
        options,
        calls: AtomicU64::new(0),
        authorization: Mutex::new(Vec::new()),
    });
    Router::new()
        .route("/v1/models", get(|| async { Json(json!({ "object": "list", "data": [{ "id": "lumen-mock", "object": "model" }] })) }))
        .route("/v1/chat/completions", post(chat))
        .route("/mock/received", get(received))
        .with_state(state)
}

async fn received(State(state): State<Arc<MockState>>) -> Json<Value> {
    let seen = state
        .authorization
        .lock()
        .map(|seen| seen.clone())
        .unwrap_or_default();
    Json(json!({ "authorization": seen }))
}

pub fn parse_prompt(prompt: &str) -> (String, Vec<Source>) {
    let question = prompt
        .rsplit_once("Question:")
        .map(|(_, q)| q.trim().to_string())
        .unwrap_or_default();
    let body = prompt
        .split("<sources>")
        .nth(1)
        .and_then(|s| s.split("</sources>").next())
        .unwrap_or_default();
    let mut sources = Vec::new();
    for block in body.split("\n[S").skip_while(|b| b.trim().is_empty()) {
        let block = block.trim_start_matches('[').trim_start_matches('S');
        let Some((tag, rest)) = block.split_once(']') else {
            continue;
        };
        let text = rest
            .split_once('\n')
            .map(|(_, t)| t.trim())
            .unwrap_or_default();
        sources.push(Source {
            tag: format!("S{}", tag.trim()),
            document_id: String::new(),
            revision: 1,
            chunk_ids: vec![],
            start: 0,
            end: 0,
            text: text.to_string(),
            tokens: 0,
            score: 0.0,
        });
    }
    (question, sources)
}

async fn chat(
    State(state): State<Arc<MockState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let n = state.calls.fetch_add(1, Ordering::Relaxed) + 1;
    let authorization = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    if let Ok(mut seen) = state.authorization.lock() {
        seen.push(authorization);
    }
    if state
        .options
        .fail_every
        .is_some_and(|k| k > 0 && n % k == 0)
    {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": { "message": "mock failure" } })),
        )
            .into_response();
    }
    let prompt = body["messages"]
        .as_array()
        .and_then(|m| m.iter().rev().find(|x| x["role"] == "user"))
        .and_then(|m| m["content"].as_str())
        .unwrap_or_default();
    let (question, sources) = parse_prompt(prompt);
    let options = &state.options;
    let tools = body["tools"].as_array().map_or(&[][..], Vec::as_slice);
    let results = if tools.is_empty() {
        None
    } else {
        tool_results(&body)
    };
    let calling = !tools.is_empty() && results.is_none();
    let answer = options
        .reply
        .clone()
        .or(results)
        .unwrap_or_else(|| extractive_answer(&question, &sources));
    let answer = match &options.append {
        Some(extra) => format!("{answer} {extra}"),
        None => answer,
    };
    let model = options
        .reply_model
        .clone()
        .unwrap_or_else(|| body["model"].as_str().unwrap_or("lumen-mock").to_string());
    let cut = options.fail_after.or(options.drop_after);
    if !body["stream"].as_bool().unwrap_or(false) {
        if cut.is_some() {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "error": { "message": "mock failure" } })),
            )
                .into_response();
        }
        tokio::time::sleep(Duration::from_millis(options.generation_ms)).await;
        return Json(json!({
            "id": "mock", "object": "chat.completion", "model": model,
            "choices": [{ "index": 0, "message": { "role": "assistant", "content": answer }, "finish_reason": "stop" }]
        }))
        .into_response();
    }
    let (fail_after, drop_after) = (options.fail_after, options.drop_after);
    let (deltas, finish) = if calling {
        (call_deltas(n, &options.calls, tools), "tool_calls")
    } else {
        let words = answer.split_inclusive(' ');
        (words.map(|w| json!({ "content": w })).collect(), "stop")
    };
    let usage = (body["stream_options"]["include_usage"] == true).then(
        || json!({ "prompt_tokens": prompt_words(&body), "completion_tokens": deltas.len() }),
    );
    let delay = match options.generation_ms {
        0 => options.delay_ms,
        total => total / deltas.len().max(1) as u64,
    };
    let stream = async_stream::stream! {
        let chunk = |choices: Value| json!({ "id": "mock", "object": "chat.completion.chunk", "model": model, "choices": choices });
        for (i, mut delta) in deltas.into_iter().enumerate() {
            if fail_after == Some(i) {
                yield Ok::<_, Infallible>(Event::default().data(json!({ "error": { "message": "mock failure" } }).to_string()));
                return;
            }
            if drop_after == Some(i) {
                return;
            }
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
            if i == 0 {
                delta["role"] = json!("assistant");
            }
            let piece = chunk(json!([{ "index": 0, "delta": delta, "finish_reason": null }]));
            yield Ok(Event::default().data(piece.to_string()));
        }
        let stop = chunk(json!([{ "index": 0, "delta": {}, "finish_reason": finish }]));
        yield Ok(Event::default().data(stop.to_string()));
        if let Some(usage) = usage {
            let mut counted = chunk(json!([]));
            counted["usage"] = usage;
            yield Ok(Event::default().data(counted.to_string()));
        }
        yield Ok(Event::default().data("[DONE]"));
    };
    Sse::new(stream).into_response()
}

fn tool_results(body: &Value) -> Option<String> {
    let messages = body["messages"].as_array()?;
    let mut results: Vec<&str> = messages
        .iter()
        .rev()
        .take_while(|m| m["role"] == "tool")
        .filter_map(|m| m["content"].as_str())
        .collect();
    results.reverse();
    (!results.is_empty()).then(|| format!("The tool said: {}", results.join(" ")))
}

fn call_deltas(request: u64, calls: &[(String, String)], tools: &[Value]) -> Vec<Value> {
    let first = tools[0]["function"]["name"].as_str().unwrap_or_default();
    let default = [(first.to_string(), "{}".to_string())];
    let calls = if calls.is_empty() { &default } else { calls };
    let mut deltas = Vec::new();
    for (index, (name, arguments)) in calls.iter().enumerate() {
        deltas.push(json!({ "tool_calls": [{
            "index": index,
            "id": format!("call_{request}_{index}"),
            "type": "function",
            "function": { "name": name, "arguments": "" },
        }] }));
        let characters: Vec<char> = arguments.chars().collect();
        for piece in characters.chunks(PIECE) {
            let piece: String = piece.iter().collect();
            deltas.push(
                json!({ "tool_calls": [{ "index": index, "function": { "arguments": piece } }] }),
            );
        }
    }
    deltas
}

fn prompt_words(body: &Value) -> usize {
    body["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["content"].as_str())
        .map(|content| content.split_whitespace().count())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sources_and_question() {
        let prompt = "<sources>\n[S1] (a.md > Intro)\nOwnership is a set of rules that govern memory in Rust programs.\n\n[S2] (b.md)\nBorrowing lets you refer to a value.\n\n</sources>\n\nQuestion: What is ownership?";
        let (q, sources) = parse_prompt(prompt);
        assert_eq!(q, "What is ownership?");
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[1].tag, "S2");
        assert!(sources[0].text.starts_with("Ownership is"));
    }
}
