use std::sync::Arc;
use std::time::Duration;

use lumen_core::events::{AnswerStatus, QueryEvent, RepairOutcome, final_answer};
use lumen_core::types::Verdict;
use lumen_core::{Error, Result};
use lumen_ingest::IngestSource;
use lumen_store::{Job, Role};
use serde_json::{Value, json};
use tokio::time::Instant;

use crate::access::Caller;
use crate::answer::AnswerRequest;
use crate::api::evidence::{SentenceLineage, SentenceState, read_lineage};
use crate::engine::Engine;
use crate::ingest::IngestReport;
use crate::retrieve::RetrieveRequest;

const PROTOCOL: &str = "2025-06-18";
const DEFAULT_COLLECTION: &str = "docs";
const POLL: Duration = Duration::from_millis(250);

const INSTRUCTIONS: &str = "Lumen searches internal documents and code that were indexed into collections. \
Call list_collections first to see what is indexed. search_knowledge is fast, needs no LLM and returns passages with exact source spans; \
prefer it when you will reason over the text yourself. ask_knowledge composes a cited answer whose sentences are checked against the evidence, \
and says 'not found' instead of guessing. check_answer takes the trace_id of an earlier answer and says which of its sentences still hold after the documents changed. index_source adds a local folder, a git repository or web pages; use absolute paths.";

type Outcome = Result<(Value, String)>;

fn tools() -> Value {
    let read_only = json!({ "readOnlyHint": true, "openWorldHint": false });
    json!([
        {
            "name": "list_collections",
            "description": "List indexed collections with their document counts and whether they are ready to search. Read-only.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": read_only
        },
        {
            "name": "search_knowledge",
            "description": "Search a collection with hybrid dense and keyword retrieval. Returns the best passages with their source URI, heading, exact character span and a calibrated confidence. Fast and needs no LLM. Read-only.",
            "inputSchema": { "type": "object", "properties": {
                "query": { "type": "string", "description": "A question or keywords" },
                "collection": { "type": "string", "description": "Collection name; defaults to 'docs' or the only collection" },
                "k": { "type": "integer", "minimum": 1, "maximum": 20, "description": "Passages to return; default 5" }
            }, "required": ["query"] },
            "annotations": read_only
        },
        {
            "name": "ask_knowledge",
            "description": "Answer a question from a collection. Each sentence is checked against its cited evidence, and the answer is 'not found' when the evidence is too weak. Uses the configured LLM when the collection's policy allows one, and otherwise quotes the best supporting sentences. Read-only.",
            "inputSchema": { "type": "object", "properties": {
                "question": { "type": "string" },
                "collection": { "type": "string", "description": "Collection name; defaults to 'docs' or the only collection" }
            }, "required": ["question"] },
            "annotations": read_only
        },
        {
            "name": "check_answer",
            "description": "Say whether an earlier answer of ask_knowledge still holds. Each sentence is live (still supported), dirty (its source changed and nobody checked it again), withdrawn (a new check did not support it) or unknown, with the text of its sources then and now. Only live means supported. Needs no LLM. Read-only.",
            "inputSchema": { "type": "object", "properties": {
                "trace_id": { "type": "string", "description": "The trace_id that ask_knowledge returned" }
            }, "required": ["trace_id"] },
            "annotations": read_only
        },
        {
            "name": "get_source",
            "description": "Return the text around a span of a document, as cited by search_knowledge or ask_knowledge. Read-only.",
            "inputSchema": { "type": "object", "properties": {
                "document_id": { "type": "string" },
                "start": { "type": "integer", "minimum": 0 },
                "end": { "type": "integer", "minimum": 0 },
                "revision": { "type": "integer", "description": "Document revision the span refers to; default the current one" },
                "context": { "type": "integer", "minimum": 0, "maximum": 4000, "description": "Characters of context on each side; default 400" }
            }, "required": ["document_id", "start", "end"] },
            "annotations": read_only
        },
        {
            "name": "index_source",
            "description": "Index a local folder or file, a git repository or web pages into a collection, creating the collection if needed. Unchanged documents are skipped, so re-running it refreshes an index cheaply. Supports Markdown, HTML, PDF, Word (.docx), plain text and source code. Returns the job at once; call job_status with its id to follow it. In a git repository, files that git ignores are left out. A collection that is already indexed is refreshed with the pipeline of the index that search reads.",
            "inputSchema": { "type": "object", "properties": {
                "collection": { "type": "string", "description": "Letters, digits, '-' or '_'" },
                "source": { "type": "string", "description": "Absolute local path, git URL (ending in .git, optionally #rev) or one web page URL" },
                "urls": { "type": "array", "items": { "type": "string" }, "description": "Several web page URLs" },
                "wait_seconds": { "type": "integer", "minimum": 0, "maximum": 600, "description": "Wait this long for the job before returning; default 0. A long wait can exceed the client's tool timeout." }
            }, "required": ["collection"] },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": true }
        },
        {
            "name": "job_status",
            "description": "Report the progress or result of an index_source job. Read-only.",
            "inputSchema": { "type": "object", "properties": {
                "job_id": { "type": "string" },
                "wait_seconds": { "type": "integer", "minimum": 0, "maximum": 600, "description": "Wait for the job to finish; default 0" }
            }, "required": ["job_id"] },
            "annotations": read_only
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

fn known(name: &str) -> bool {
    tools()
        .as_array()
        .is_some_and(|all| all.iter().any(|t| t["name"] == name))
}

pub fn called_tools(body: &Value) -> Vec<String> {
    body.as_array()
        .map_or(std::slice::from_ref(body), Vec::as_slice)
        .iter()
        .filter(|r| r["method"] == "tools/call" && r.get("id").is_some())
        .filter_map(|r| r["params"]["name"].as_str())
        .filter(|name| known(name))
        .map(String::from)
        .collect()
}

fn invalid_request() -> Value {
    fail(
        &Value::Null,
        -32600,
        "invalid request: expected a JSON-RPC object or a non-empty batch of them",
    )
}

pub async fn respond(engine: &Arc<Engine>, caller: &Caller, body: Value) -> Option<Value> {
    match body {
        Value::Array(batch) if batch.is_empty() => Some(invalid_request()),
        Value::Array(batch) => {
            let mut out = Vec::new();
            for request in batch {
                out.extend(handle(engine, caller, request).await);
            }
            (!out.is_empty()).then_some(Value::Array(out))
        }
        single => handle(engine, caller, single).await,
    }
}

async fn handle(engine: &Arc<Engine>, caller: &Caller, request: Value) -> Option<Value> {
    if !request.is_object() {
        return Some(invalid_request());
    }
    let id = request.get("id").cloned()?;
    let method = request["method"].as_str().unwrap_or_default();
    let response = match method {
        "initialize" => ok(
            &id,
            json!({
                "protocolVersion": PROTOCOL,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "lumen", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS
            }),
        ),
        "ping" => ok(&id, json!({})),
        "tools/list" => ok(&id, json!({ "tools": tools() })),
        "tools/call" => {
            let name = request["params"]["name"].as_str().unwrap_or_default();
            if known(name) {
                ok(
                    &id,
                    call(engine, caller, name, &request["params"]["arguments"]).await,
                )
            } else {
                fail(&id, -32602, &format!("unknown tool: {name}"))
            }
        }
        _ => fail(&id, -32601, &format!("method not found: {method}")),
    };
    Some(response)
}

async fn call(engine: &Arc<Engine>, caller: &Caller, name: &str, args: &Value) -> Value {
    let outcome = match name {
        "list_collections" => list_collections(engine, caller),
        "search_knowledge" => search(engine, caller, args).await,
        "ask_knowledge" => ask(engine, caller, args).await,
        "check_answer" => check_answer(engine, caller, args).await,
        "get_source" => source(engine, caller, args),
        "index_source" => index_source(engine, caller, args).await,
        _ => job_status(engine, caller, args).await,
    };
    match outcome {
        Ok((structured, text)) => tool_result(structured, text, false),
        Err(e) => {
            let message = explain(engine, caller, &e);
            tool_result(json!({ "error": message }), message, true)
        }
    }
}

fn collection_names(engine: &Engine, caller: &Caller) -> String {
    let names: Vec<String> = engine
        .readable_collections(caller)
        .unwrap_or_default()
        .into_iter()
        .map(|c| c.name)
        .collect();
    match names.is_empty() {
        true => "none yet; call index_source to add documents".into(),
        false => names.join(", "),
    }
}

fn explain(engine: &Engine, caller: &Caller, e: &Error) -> String {
    match e {
        Error::NotFound(what) if what.starts_with("collection") => {
            format!(
                "{e}. Available collections: {}",
                collection_names(engine, caller)
            )
        }
        _ => e.to_string(),
    }
}

fn text_arg(args: &Value, key: &str) -> Result<String> {
    args[key]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or_else(|| Error::Invalid(format!("`{key}` is required")))
}

fn collection_arg(engine: &Engine, caller: &Caller, args: &Value) -> Result<String> {
    if let Ok(name) = text_arg(args, "collection") {
        return Ok(engine.readable(caller, &name)?.name);
    }
    let all = engine.readable_collections(caller)?;
    let fallback = all
        .iter()
        .find(|c| c.name == DEFAULT_COLLECTION)
        .or(if all.len() == 1 { all.first() } else { None });
    fallback.map(|c| c.name.clone()).ok_or_else(|| {
        Error::Invalid(format!(
            "pass `collection`; available collections: {}",
            collection_names(engine, caller)
        ))
    })
}

fn list_collections(engine: &Engine, caller: &Caller) -> Outcome {
    let collections: Vec<Value> = engine
        .readable_collections(caller)?
        .into_iter()
        .map(|c| {
            json!({
                "name": c.name, "id": c.id, "documents": c.document_count,
                "ready": c.default_index_id.is_some()
            })
        })
        .collect();
    let text = match collections.is_empty() {
        true => {
            "No collections yet. Call index_source to add a folder, git repository or web pages."
                .into()
        }
        false => collections
            .iter()
            .map(|c| {
                let state = if c["ready"] == true {
                    "ready"
                } else {
                    "not indexed"
                };
                format!(
                    "{}: {} documents, {state}",
                    c["name"].as_str().unwrap_or(""),
                    c["documents"]
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
    };
    Ok((json!({ "collections": collections }), text))
}

async fn search(engine: &Arc<Engine>, caller: &Caller, args: &Value) -> Outcome {
    let k = args["k"].as_u64().unwrap_or(5).clamp(1, 20) as usize;
    let req = RetrieveRequest {
        collection: collection_arg(engine, caller, args)?,
        query: text_arg(args, "query")?,
        ..Default::default()
    };
    let r = engine.retrieve(&req).await?;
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
    let header = format!(
        "{} passages from '{}' in {:.0} ms, confidence {confidence:.2}",
        results.len(),
        r.collection.name,
        r.timings.total_ms
    );
    let body = results
        .iter()
        .enumerate()
        .map(|(i, h)| {
            format!(
                "[{}] {} {} (document {} chars {}..{})\n{}",
                i + 1,
                h["uri"].as_str().unwrap_or(""),
                h["heading"].as_str().unwrap_or(""),
                h["document_id"].as_str().unwrap_or(""),
                h["start"],
                h["end"],
                h["text"].as_str().unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n---\n\n");
    Ok((
        json!({ "trace_id": trace_id, "confidence": confidence, "results": results }),
        format!("{header}\n\n{body}"),
    ))
}

async fn ask(engine: &Arc<Engine>, caller: &Caller, args: &Value) -> Outcome {
    let req = AnswerRequest {
        retrieve: RetrieveRequest {
            collection: collection_arg(engine, caller, args)?,
            query: text_arg(args, "question")?,
            ..Default::default()
        },
        ..Default::default()
    };
    if let Some(collection) = engine.store.collection(&req.retrieve.collection)? {
        engine.require_model(&collection, &req).await?;
    }
    let mut rx = engine.answer(req, "mcp");
    let mut events = Vec::new();
    while let Some(ev) = rx.recv().await {
        events.push(ev);
    }
    let shown = final_answer(&events).map_err(|e| Error::Upstream(e.to_string()))?;
    let mut claims = Vec::new();
    let mut sources = Vec::new();
    let mut summary = json!({});
    let mut reason = None;
    let mut repairs = Vec::new();
    for ev in events {
        match ev {
            QueryEvent::Retrieval { sources: s, .. } => sources = s,
            QueryEvent::ClaimCheck(c) => claims.push(c.claim),
            QueryEvent::Abstain { message, .. } => reason = Some(message),
            QueryEvent::Done {
                trace_id,
                status,
                abstained,
                confidence,
                coverage,
                repairs: done,
                ..
            } => {
                repairs = done;
                summary = json!({ "trace_id": trace_id, "status": status, "abstained": abstained, "confidence": confidence, "coverage": coverage });
            }
            _ => {}
        }
    }
    let abstained = shown.status == AnswerStatus::Abstained;
    let repaired = match shown.status {
        AnswerStatus::Verified => repairs
            .iter()
            .filter(|r| r.outcome == RepairOutcome::Repaired)
            .count(),
        _ => 0,
    };
    let withheld = match shown.status {
        AnswerStatus::Verified => claims
            .iter()
            .filter(|c| c.verdict != Verdict::Supported)
            .count()
            .saturating_sub(repaired),
        _ => 0,
    };
    let text = if abstained {
        format!(
            "Not found: {} (confidence {:.2}).",
            shown.text.trim_end_matches('.'),
            summary["confidence"].as_f64().unwrap_or(0.0)
        )
    } else {
        let refs: Vec<String> = sources
            .iter()
            .map(|s| {
                let uri = engine
                    .store
                    .document(&s.document_id)
                    .ok()
                    .flatten()
                    .map(|d| d.uri)
                    .unwrap_or_default();
                format!(
                    "[{}] {uri} (document {} r{} chars {}..{})",
                    s.tag, s.document_id, s.revision, s.start, s.end
                )
            })
            .collect();
        let note = match withheld {
            0 => String::new(),
            1 => "\n\n1 sentence was withheld because the sources do not fully support it."
                .to_string(),
            n => format!(
                "\n\n{n} sentences were withheld because the sources do not fully support them."
            ),
        };
        format!("{}{note}\n\n{}", shown.display(), refs.join("\n"))
    };
    let evidence: Vec<Value> = claims
        .iter()
        .map(|c| json!({ "sentence": c.sentence, "verdict": c.verdict, "score": c.score, "evidence": c.evidence }))
        .collect();
    summary["answer"] = if abstained {
        Value::Null
    } else {
        json!(shown.text)
    };
    summary["withheld_sentences"] = json!(withheld);
    if repaired > 0 {
        summary["repaired_sentences"] = json!(repaired);
        summary["repairs"] = json!(repairs);
    }
    summary["abstain_reason"] = json!(reason);
    summary["claims"] = json!(evidence);
    summary["sources"] = json!(sources);
    Ok((summary, text))
}

async fn check_answer(engine: &Arc<Engine>, caller: &Caller, args: &Value) -> Outcome {
    let id = text_arg(args, "trace_id")?;
    let (engine, caller) = (engine.clone(), caller.clone());
    let lineage = tokio::task::spawn_blocking(move || read_lineage(&engine, &caller, &id))
        .await
        .map_err(|e| Error::Io(std::io::Error::other(e)))??;
    let live = lineage
        .sentences
        .iter()
        .filter(|s| s.state == SentenceState::Live)
        .count();
    let lines: Vec<String> = lineage.sentences.iter().map(sentence_line).collect();
    let text = format!(
        "Sentences that still hold: {live} of {}.\n\n{}",
        lines.len(),
        lines.join("\n")
    );
    Ok((serde_json::to_value(&lineage).unwrap_or_default(), text))
}

fn sentence_line(sentence: &SentenceLineage) -> String {
    let state = match sentence.state {
        SentenceState::Live => "live",
        SentenceState::Dirty => "dirty",
        SentenceState::Withdrawn => "withdrawn",
        SentenceState::Unknown => "unknown",
    };
    let mut line = format!("[{state}] {}", sentence.sentence);
    for place in &sentence.places {
        match &place.current {
            None => line.push_str(&format!("\n  {}: the text is gone", place.uri)),
            Some(now) if place.text.as_ref() != Some(&now.text) => {
                line.push_str(&format!("\n  {} now says: {}", place.uri, now.text));
            }
            Some(_) => {}
        }
    }
    line
}

fn offset_arg(args: &Value, key: &str) -> Result<usize> {
    args[key]
        .as_u64()
        .map(|offset| offset as usize)
        .ok_or_else(|| {
            Error::Invalid(format!(
                "`{key}` is required: a character offset of 0 or more"
            ))
        })
}

fn source(engine: &Arc<Engine>, caller: &Caller, args: &Value) -> Outcome {
    let document_id = text_arg(args, "document_id")?;
    let start = offset_arg(args, "start")?;
    let end = offset_arg(args, "end")?;
    let context = args["context"].as_u64().unwrap_or(400).min(4000) as usize;
    let revision = args["revision"]
        .as_u64()
        .map(|r| u32::try_from(r).unwrap_or(u32::MAX));
    let p =
        crate::api::routes::passage(engine, caller, &document_id, revision, start, end, context)?;
    let text = format!(
        "{} r{} [{}..{}]\n…{}>>>{}<<<{}…",
        p.uri, p.revision, p.start, p.end, p.before, p.text, p.after
    );
    Ok((serde_json::to_value(&p).unwrap_or_default(), text))
}

fn wait_arg(args: &Value) -> Duration {
    Duration::from_secs(args["wait_seconds"].as_u64().unwrap_or(0).min(600))
}

async fn index_source(engine: &Arc<Engine>, caller: &Caller, args: &Value) -> Outcome {
    let urls: Vec<String> = args["urls"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|u| u.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let source = match (text_arg(args, "source"), urls.is_empty()) {
        (Ok(_), false) => return Err(Error::Invalid("pass `source` or `urls`, not both".into())),
        (Ok(s), true) => IngestSource::parse(&s),
        (Err(_), false) => IngestSource::Urls(urls),
        (Err(_), true) => return Err(Error::Invalid("pass `source` or `urls`".into())),
    };
    if !matches!(source, IngestSource::Urls(_)) {
        caller.require(Role::Admin)?;
    }
    if let IngestSource::Path(path) = &source {
        if !path.is_absolute() {
            return Err(Error::Invalid(format!(
                "`source` must be an absolute path, as the server sees it; got '{}'",
                path.display()
            )));
        }
        if !path.exists() {
            return Err(Error::NotFound(format!(
                "'{}' on the server",
                path.display()
            )));
        }
    }
    let name = text_arg(args, "collection")?;
    let collection = engine.collection_or_create(caller, &name)?;
    let searched = match &collection.default_index_id {
        Some(id) => engine.store.index(id)?.map(|index| index.pipeline),
        None => None,
    };
    let pipeline = engine.pipeline(searched.as_deref())?;
    let scratch = engine.config.data_dir.join("scratch");
    let (job, _) = engine.start_ingest(collection, pipeline, None, |fetched| async move {
        lumen_ingest::load(&source, &scratch, &*fetched).await
    })?;
    wait_for(engine, caller, &job.id, wait_arg(args)).await
}

async fn job_status(engine: &Arc<Engine>, caller: &Caller, args: &Value) -> Outcome {
    wait_for(engine, caller, &text_arg(args, "job_id")?, wait_arg(args)).await
}

async fn wait_for(engine: &Engine, caller: &Caller, job_id: &str, wait: Duration) -> Outcome {
    let deadline = Instant::now() + wait;
    loop {
        let job = engine.readable_job(caller, job_id)?;
        let finished = matches!(job.status.as_str(), "succeeded" | "failed" | "interrupted");
        if finished || Instant::now() >= deadline {
            return describe_job(job);
        }
        tokio::time::sleep(POLL).await;
    }
}

fn describe_job(job: Job) -> Outcome {
    let message = job.message.clone().unwrap_or_default();
    let text = match job.status.as_str() {
        "succeeded" => match serde_json::from_str::<IngestReport>(&message) {
            Ok(r) => {
                let summary = format!(
                    "Indexed {} documents ({} new, {} updated, {} unchanged) into {} chunks in {:.1} s.",
                    r.documents,
                    r.inserted,
                    r.updated,
                    r.unchanged,
                    r.chunks,
                    r.elapsed_ms / 1000.0
                );
                match r.skipped.is_empty() {
                    true => summary,
                    false => format!(
                        "{summary}\nSkipped {} that could not be fetched:\n{}",
                        r.skipped.len(),
                        r.skipped.join("\n")
                    ),
                }
            }
            Err(_) => "Indexing finished.".into(),
        },
        "failed" => return Err(Error::Invalid(format!("indexing failed: {message}"))),
        "interrupted" => return Err(Error::Invalid(format!("indexing {message}"))),
        _ => {
            let note = match message.is_empty() {
                true => String::new(),
                false => format!(": {message}"),
            };
            format!(
                "Still indexing ({:.0}%{note}). Call job_status with job_id {} to follow it.",
                job.progress * 100.0,
                job.id
            )
        }
    };
    Ok((serde_json::to_value(&job).unwrap_or_default(), text))
}

pub async fn serve_stdio(engine: Arc<Engine>) -> std::io::Result<()> {
    let stdin = tokio::io::BufReader::new(tokio::io::stdin());
    serve_lines(&engine, stdin, tokio::io::stdout()).await
}

pub async fn serve_lines(
    engine: &Arc<Engine>,
    mut input: impl tokio::io::AsyncBufRead + Unpin,
    mut output: impl tokio::io::AsyncWrite + Unpin,
) -> std::io::Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let mut line = Vec::new();
    while input.read_until(b'\n', &mut line).await? > 0 {
        let request = line.trim_ascii();
        let response = match serde_json::from_slice::<Value>(request) {
            _ if request.is_empty() => None,
            Ok(request) => respond(engine, &Caller::Owner, request).await,
            Err(e) => Some(fail(&Value::Null, -32700, &format!("parse error: {e}"))),
        };
        if let Some(r) = response {
            output.write_all(format!("{r}\n").as_bytes()).await?;
            output.flush().await?;
        }
        line.clear();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(message: Option<&str>) -> Job {
        Job {
            id: "j1".into(),
            kind: "ingest".into(),
            collection_id: None,
            status: "queued".into(),
            progress: 0.0,
            message: message.map(String::from),
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn only_known_tool_calls_are_named_for_the_audit() {
        let call =
            |name: &str| json!({ "id": 1, "method": "tools/call", "params": { "name": name } });
        assert_eq!(called_tools(&call("index_source")), ["index_source"]);
        let batch = json!([
            call("list_collections"),
            call("made up
        POST /v1/forged"),
            { "id": 2, "method": "initialize" },
            { "method": "tools/call", "params": { "name": "index_source" } },
        ]);
        assert_eq!(called_tools(&batch), ["list_collections"]);
    }

    #[test]
    fn a_queued_job_without_a_message_reads_cleanly() {
        let (_, text) = describe_job(job(None)).unwrap();
        assert!(text.starts_with("Still indexing (0%). Call job_status"));
        let (_, text) = describe_job(job(Some("notes/a.md"))).unwrap();
        assert!(text.starts_with("Still indexing (0%: notes/a.md)."));
    }
}
