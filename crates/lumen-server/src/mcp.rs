use std::sync::Arc;

use lumen_core::events::QueryEvent;
use serde_json::{Value, json};

use crate::answer::AnswerRequest;
use crate::engine::Engine;
use crate::retrieve::RetrieveRequest;

const PROTOCOL: &str = "2025-06-18";

fn tools() -> Value {
    json!([
        {
            "name": "search_knowledge",
            "description": "Search an indexed collection. Returns passages with exact source spans (document id, character start and end) and a calibrated confidence. Read-only.",
            "inputSchema": { "type": "object", "properties": {
                "query": { "type": "string" },
                "collection": { "type": "string", "description": "Collection name; defaults to 'docs'" },
                "k": { "type": "integer", "minimum": 1, "maximum": 20 }
            }, "required": ["query"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "ask_knowledge",
            "description": "Answer a question from an indexed collection. Each sentence is checked against its cited evidence. Returns 'not found' when the evidence is too weak. Read-only.",
            "inputSchema": { "type": "object", "properties": {
                "question": { "type": "string" },
                "collection": { "type": "string" }
            }, "required": ["question"] },
            "annotations": { "readOnlyHint": true }
        },
        {
            "name": "get_source",
            "description": "Return the passage around a span of a document, as cited by search_knowledge or ask_knowledge. Read-only.",
            "inputSchema": { "type": "object", "properties": {
                "document_id": { "type": "string" },
                "start": { "type": "integer" },
                "end": { "type": "integer" },
                "revision": { "type": "integer", "description": "Document revision the span refers to; default the current one" },
                "context": { "type": "integer", "description": "Characters of context on each side; default 400" }
            }, "required": ["document_id", "start", "end"] },
            "annotations": { "readOnlyHint": true }
        }
    ])
}

fn ok(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn fail(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn tool_result(structured: Value, text: String, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "structuredContent": structured, "isError": is_error })
}

pub async fn handle(engine: &Arc<Engine>, request: Value) -> Option<Value> {
    let id = request.get("id").cloned();
    let method = request["method"].as_str().unwrap_or_default();
    let id = match id {
        Some(id) => id,
        None => return None,
    };
    let response = match method {
        "initialize" => ok(
            &id,
            json!({
                "protocolVersion": PROTOCOL,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "lumen", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Lumen answers from indexed documents with evidence spans. Prefer ask_knowledge for questions and search_knowledge for finding passages."
            }),
        ),
        "ping" => ok(&id, json!({})),
        "tools/list" => ok(&id, json!({ "tools": tools() })),
        "tools/call" => {
            let name = request["params"]["name"].as_str().unwrap_or_default();
            let args = request["params"]["arguments"].clone();
            ok(&id, call(engine, name, &args).await)
        }
        _ => fail(&id, -32601, &format!("method not found: {method}")),
    };
    Some(response)
}

async fn call(engine: &Arc<Engine>, name: &str, args: &Value) -> Value {
    let collection = args["collection"].as_str().unwrap_or("docs").to_string();
    match name {
        "search_knowledge" => {
            let query = args["query"].as_str().unwrap_or_default().to_string();
            let k = args["k"].as_u64().unwrap_or(5).clamp(1, 20) as usize;
            let req = RetrieveRequest {
                collection,
                query,
                k: Some(k),
                ..Default::default()
            };
            match engine.retrieve(&req).await {
                Ok(r) => {
                    let trace_id = engine.record_retrieval(&r, "mcp");
                    let confidence = engine.calibration().confidence(&r.signals);
                    let results: Vec<Value> = r
                        .hits
                        .iter()
                        .take(k)
                        .map(|h| {
                            json!({
                                "document_id": h.chunk.document_id, "uri": h.document_uri, "start": h.chunk.start, "end": h.chunk.end,
                                "heading": h.chunk.heading_path.join(" > "), "score": h.rerank_score.or(h.dense_score).unwrap_or(h.fused_score),
                                "text": h.chunk.text
                            })
                        })
                        .collect();
                    let text = results
                        .iter()
                        .map(|r| {
                            format!(
                                "{} [{}..{}] {}\n{}",
                                r["uri"],
                                r["start"],
                                r["end"],
                                r["heading"].as_str().unwrap_or(""),
                                r["text"].as_str().unwrap_or("")
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n---\n\n");
                    tool_result(
                        json!({ "trace_id": trace_id, "confidence": confidence, "results": results }),
                        text,
                        false,
                    )
                }
                Err(e) => tool_result(json!({ "error": e.to_string() }), e.to_string(), true),
            }
        }
        "ask_knowledge" => {
            let question = args["question"].as_str().unwrap_or_default().to_string();
            let req = AnswerRequest {
                retrieve: RetrieveRequest {
                    collection,
                    query: question,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut rx = engine.answer(req, "mcp");
            let mut answer = String::new();
            let mut claims = Vec::new();
            let mut sources = Vec::new();
            let mut summary = json!({});
            let mut error = None;
            while let Some(ev) = rx.recv().await {
                match ev {
                    QueryEvent::Retrieval { sources: s, .. } => sources = s,
                    QueryEvent::Token { text } => answer.push_str(&text),
                    QueryEvent::ClaimCheck(c) => claims.push(c),
                    QueryEvent::Done {
                        trace_id,
                        abstained,
                        confidence,
                        coverage,
                        ..
                    } => {
                        summary = json!({ "trace_id": trace_id, "abstained": abstained, "confidence": confidence, "coverage": coverage });
                    }
                    QueryEvent::Error { message } => error = Some(message),
                    _ => {}
                }
            }
            if let Some(message) = error {
                return tool_result(json!({ "error": message }), message, true);
            }
            let abstained = summary["abstained"].as_bool().unwrap_or(false);
            let text = if abstained {
                format!(
                    "Not found: the indexed documents do not support an answer (confidence {:.2}).",
                    summary["confidence"].as_f64().unwrap_or(0.0)
                )
            } else {
                let refs: Vec<String> = sources
                    .iter()
                    .map(|s| {
                        format!(
                            "[{}] document {} r{} chars {}..{}",
                            s.tag, s.document_id, s.revision, s.start, s.end
                        )
                    })
                    .collect();
                format!("{answer}\n\n{}", refs.join("\n"))
            };
            let evidence: Vec<Value> = claims
                .iter()
                .map(|c| json!({ "sentence": c.sentence, "verdict": c.verdict, "score": c.score, "evidence": c.evidence }))
                .collect();
            summary["answer"] = json!(if abstained {
                Value::Null
            } else {
                json!(answer)
            });
            summary["claims"] = json!(evidence);
            summary["sources"] = json!(sources);
            tool_result(summary, text, false)
        }
        "get_source" => {
            let document_id = args["document_id"].as_str().unwrap_or_default();
            let start = args["start"].as_u64().unwrap_or(0) as usize;
            let end = args["end"].as_u64().unwrap_or(0) as usize;
            let context = args["context"].as_u64().unwrap_or(400).min(4000) as usize;
            let revision = args["revision"].as_u64().map(|r| r as u32);
            match crate::api::routes::passage(engine, document_id, revision, start, end, context) {
                Ok(p) => {
                    let text = format!(
                        "{} r{} [{}..{}]\n…{}>>>{}<<<{}…",
                        p.uri, p.revision, p.start, p.end, p.before, p.text, p.after
                    );
                    tool_result(serde_json::to_value(&p).unwrap_or_default(), text, false)
                }
                Err(e) => tool_result(json!({ "error": e.to_string() }), e.to_string(), true),
            }
        }
        other => tool_result(
            json!({ "error": "unknown tool" }),
            format!("unknown tool: {other}"),
            true,
        ),
    }
}

pub async fn serve_stdio(engine: Arc<Engine>) -> std::io::Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(request) => handle(&engine, request).await,
            Err(e) => Some(fail(&Value::Null, -32700, &format!("parse error: {e}"))),
        };
        if let Some(r) = response {
            stdout.write_all(format!("{r}\n").as_bytes()).await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}
