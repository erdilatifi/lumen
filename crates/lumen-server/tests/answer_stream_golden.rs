use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use lumen_core::config::{PipelineConfig, RepairConfig};
use lumen_core::events::QueryEvent;
use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_server::answer::{AnswerRequest, REFUSAL};
use lumen_server::retrieve::RetrieveRequest;
use lumen_server::{Engine, ServerConfig};
use serde_json::{Map, Value, json};
use tokio::sync::watch;

const RECORD: &str = "LUMEN_RECORD_ANSWER_GOLDEN";
const PATIENCE: Duration = Duration::from_secs(30);

const OWNERSHIP: &str = "# Ownership\n\nOwnership is a set of rules that govern how a Rust program manages memory. Each value in Rust has an owner. There can only be one owner at a time. When the owner goes out of scope, the value will be dropped.";
const BORROWING: &str = "# References and Borrowing\n\nA reference lets you refer to a value without taking ownership of it. At any given time, you can have either one mutable reference or any number of immutable references. References must always be valid.";
const LIFETIMES: &str = "# Lifetimes\n\nLifetimes ensure that references are valid as long as we need them to be. Every reference in Rust has a lifetime, which is the scope for which that reference is valid. Lifetime annotations describe the relationships of the lifetimes of multiple references.";
const LIBRARY: &[(&str, &str)] = &[
    ("ownership.md", OWNERSHIP),
    ("borrowing.md", BORROWING),
    ("lifetimes.md", LIFETIMES),
];
const ONE_SENTENCE: &[(&str, &str)] = &[(
    "lifetimes.md",
    "# Lifetimes\n\nLifetimes ensure that references are valid as long as we need them to be.",
)];

const TIMEOUTS: &[(&str, &str)] = &[(
    "timeouts.md",
    "# Timeouts\n\nThe default timeout is 30 seconds. Retries are allowed after a failure.",
)];
const TWO_PARTS: &str = "What is the default timeout, and how many retries are allowed?";
const TIMEOUT: &str = "The default timeout is 30 seconds [S1].";

const QUESTION: &str =
    "Do lifetimes ensure that references are valid as long as we need them to be?";
const FIRST: &str =
    "Lifetimes ensure that references are valid as long as we need them to be [S1]. ";
const SECOND: &str = "Every reference in Rust has a lifetime, which is the scope for which that reference is valid [S1]. ";
const WRONG: &str = "Lifetimes were introduced in 1850 by the Royal Society [S1].";
const REWRITE: &str =
    "Lifetime annotations describe the relationships of the lifetimes of multiple references [S1].";

#[derive(Clone, Copy)]
enum Step {
    Say(&'static str),
    AwaitChecks(usize),
    Fail,
    Hang,
}

#[derive(Clone, Copy)]
enum Model {
    Streams(&'static [Step]),
    Unavailable,
    Forbidden,
}

struct Case {
    docs: &'static [(&'static str, &'static str)],
    question: &'static str,
    model: Model,
    rewrite: Option<&'static str>,
    verify: Option<bool>,
    slots: Option<bool>,
    complete: Option<bool>,
    leave_after_checks: Option<usize>,
}

impl Case {
    fn new(model: Model) -> Self {
        Self {
            docs: LIBRARY,
            question: QUESTION,
            model,
            rewrite: None,
            verify: None,
            slots: None,
            complete: None,
            leave_after_checks: None,
        }
    }

    fn says(steps: &'static [Step]) -> Self {
        Self::new(Model::Streams(steps))
    }
}

#[derive(Clone)]
struct Mock {
    model: Model,
    rewrite: &'static str,
    checks: watch::Receiver<usize>,
}

fn delta(text: &str) -> Event {
    let chunk = json!({ "id": "m", "object": "chat.completion.chunk", "model": "lumen-mock",
        "choices": [{ "index": 0, "delta": { "content": text }, "finish_reason": null }] });
    Event::default().data(chunk.to_string())
}

async fn chat(State(mock): State<Mock>, Json(body): Json<Value>) -> Response {
    let rewriting = body["messages"][0]["content"]
        .as_str()
        .is_some_and(|system| system.contains("You correct one sentence"));
    let streaming = body["stream"].as_bool().unwrap_or(false);
    if rewriting && !streaming {
        return Json(json!({ "id": "m", "object": "chat.completion", "model": "lumen-mock",
            "choices": [{ "index": 0, "message": { "role": "assistant", "content": mock.rewrite }, "finish_reason": "stop" }] }))
        .into_response();
    }
    let model = if rewriting {
        Model::Streams(&[])
    } else {
        mock.model
    };
    let rewritten = rewriting.then_some(mock.rewrite);
    let Model::Streams(steps) = model else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": { "message": "mock failure" } })),
        )
            .into_response();
    };
    let mut checks = mock.checks.clone();
    let events = async_stream::stream! {
        if let Some(text) = rewritten {
            yield Ok::<_, Infallible>(delta(text));
        }
        for step in steps {
            match step {
                Step::Say(text) => yield Ok(delta(text)),
                Step::AwaitChecks(n) => {
                    let _ = tokio::time::timeout(PATIENCE, checks.wait_for(|seen| seen >= n)).await;
                }
                Step::Fail => {
                    let error = json!({ "error": { "message": "mock failure" } });
                    yield Ok(Event::default().data(error.to_string()));
                    return;
                }
                Step::Hang => std::future::pending::<()>().await,
            }
        }
        let stop = json!({ "id": "m", "object": "chat.completion.chunk", "model": "lumen-mock",
            "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }] });
        yield Ok(Event::default().data(stop.to_string()));
        yield Ok(Event::default().data("[DONE]"));
    };
    Sse::new(events).into_response()
}

async fn engine(case: &Case, mock: Mock, dir: &std::path::Path) -> Arc<Engine> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new()
        .route("/v1/chat/completions", post(chat))
        .with_state(mock);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    pipeline.generation.provider = "mock".into();
    pipeline.verify.repair = case.rewrite.map(|_| RepairConfig {
        quote: false,
        rewrite: true,
        max_rewrites: 1,
        ..RepairConfig::default()
    });
    let provider = serde_json::from_value(json!({
        "name": "mock",
        "base_url": format!("http://{addr}/v1"),
        "model": "lumen-mock",
        "local": true,
        "timeout_secs": 60,
    }))
    .unwrap();
    let engine = Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: vec![provider],
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 6000,
        latency_budget_ms: 20_000,
        no_llm: matches!(case.model, Model::Forbidden),
        verify_open: false,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling: Default::default(),
        capture_verify: true,
        retention_days: 90,
        review: Default::default(),
        consolidation: Default::default(),
    })
    .unwrap();
    let collection = engine
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
    let docs: Vec<SourceDoc> = case
        .docs
        .iter()
        .map(|(uri, text)| SourceDoc {
            uri: (*uri).into(),
            title: (*uri).into(),
            kind: DocKind::Markdown,
            language: None,
            text: (*text).into(),
        })
        .collect();
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(&collection, docs.into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    engine
}

async fn observe(case: Case) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let (seen, checks) = watch::channel(0);
    let mock = Mock {
        model: case.model,
        rewrite: case.rewrite.unwrap_or_default(),
        checks,
    };
    let engine = engine(&case, mock, dir.path()).await;
    let request = AnswerRequest {
        retrieve: RetrieveRequest {
            collection: "docs".into(),
            query: case.question.into(),
            ..RetrieveRequest::default()
        },
        provider: Some("mock".into()),
        verify: case.verify,
        slots: case.slots,
        complete: case.complete,
        ..AnswerRequest::default()
    };
    let mut receiver = engine.answer(request, "test");
    let mut events = Vec::new();
    let mut trace_id = None;
    while let Some(event) = tokio::time::timeout(PATIENCE, receiver.recv())
        .await
        .expect("the answer stream stalled")
    {
        if let QueryEvent::Retrieval { trace_id: id, .. } = &event {
            trace_id = Some(id.clone());
        }
        let checked = matches!(event, QueryEvent::ClaimCheck(_));
        events.push(serde_json::to_value(&event).unwrap());
        if checked {
            seen.send_modify(|count| *count += 1);
            if case.leave_after_checks == Some(*seen.borrow()) {
                break;
            }
        }
    }
    drop(receiver);
    let trace_id = trace_id.expect("a retrieval event");
    let mut trace = None;
    for _ in 0..400 {
        trace = engine.store.trace(&trace_id).unwrap();
        if trace.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let trace = serde_json::to_value(trace.expect("trace written")).unwrap();
    json!({ "events": events, "trace": trace })
}

struct Placeholders {
    id: regex::Regex,
    seen: Vec<String>,
}

impl Placeholders {
    fn apply(&mut self, key: &str, value: Value) -> Value {
        match value {
            Value::Object(map) => {
                let mut entries: Vec<_> = map.into_iter().collect();
                entries.sort_by(|a, b| a.0.cmp(&b.0));
                let mut out = Map::new();
                for (key, value) in entries {
                    let value = self.apply(&key, value);
                    out.insert(key, value);
                }
                Value::Object(out)
            }
            Value::Array(items) => items.into_iter().map(|v| self.apply(key, v)).collect(),
            Value::String(text) => Value::String(self.ids(&text)),
            Value::Number(_) if key == "created_at" => json!("<time>"),
            Value::Number(n)
                if (key == "ms" || key.ends_with("_ms")) && n.as_f64() != Some(0.0) =>
            {
                json!("<duration>")
            }
            Value::Number(n) if n.is_f64() => {
                let exact = n.as_f64().unwrap();
                json!(format!("{exact:.11e}").parse::<f64>().unwrap())
            }
            other => other,
        }
    }

    fn ids(&mut self, text: &str) -> String {
        let seen = &mut self.seen;
        self.id
            .replace_all(text, |found: &regex::Captures| {
                let id = found[0].to_string();
                let n = seen.iter().position(|s| *s == id).unwrap_or_else(|| {
                    seen.push(id);
                    seen.len() - 1
                });
                format!("<id-{}>", n + 1)
            })
            .into_owned()
    }
}

async fn check(name: &str, case: Case) {
    let mut placeholders = Placeholders {
        id: regex::Regex::new(r"\b[0-9a-f]{12}7[0-9a-f]{19}\b").unwrap(),
        seen: Vec::new(),
    };
    let observed = placeholders.apply("", observe(case).await);
    let observed = serde_json::to_string_pretty(&observed).unwrap() + "\n";
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/answer")
        .join(format!("{name}.json"));
    if std::env::var_os(RECORD).is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, observed).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; record with {RECORD}=1", path.display()))
        .replace("\r\n", "\n");
    if observed != expected {
        let line = observed
            .lines()
            .zip(expected.lines())
            .take_while(|(a, b)| a == b)
            .count();
        let around = |text: &str| {
            text.lines()
                .skip(line.saturating_sub(5))
                .take(10)
                .collect::<Vec<_>>()
                .join("\n")
        };
        panic!(
            "{name} differs from the recording at line {}\n--- recorded\n{}\n--- now\n{}",
            line + 1,
            around(&expected),
            around(&observed)
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_supported_answer() {
    const STEPS: &[Step] = &[Step::Say(FIRST), Step::Say(SECOND), Step::AwaitChecks(1)];
    check("supported", Case::says(STEPS)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_from_the_model() {
    const STEPS: &[Step] = &[Step::Say(REFUSAL)];
    check("refusal", Case::says(STEPS)).await;
}

const PARTLY_WRONG: &[Step] = &[
    Step::Say(FIRST),
    Step::Say(SECOND),
    Step::AwaitChecks(1),
    Step::Say(WRONG),
    Step::AwaitChecks(2),
];

#[tokio::test(flavor = "multi_thread")]
async fn a_repair_that_works() {
    let case = Case {
        rewrite: Some(REWRITE),
        ..Case::says(PARTLY_WRONG)
    };
    check("repair_works", case).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repair_that_fails() {
    let case = Case {
        rewrite: Some(WRONG),
        ..Case::says(PARTLY_WRONG)
    };
    check("repair_fails", case).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_leaves_in_the_middle() {
    const STEPS: &[Step] = &[Step::Say(FIRST), Step::Say(SECOND), Step::Hang];
    let case = Case {
        leave_after_checks: Some(1),
        ..Case::says(STEPS)
    };
    check("cancelled", case).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_provider_error_before_the_first_token() {
    const STEPS: &[Step] = &[Step::Fail];
    check("error_before_first_token", Case::says(STEPS)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_provider_error_in_the_middle() {
    const STEPS: &[Step] = &[
        Step::Say(FIRST),
        Step::Say(SECOND),
        Step::AwaitChecks(1),
        Step::Fail,
    ];
    check("error_midstream", Case::says(STEPS)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unavailable_provider_falls_back_to_extraction() {
    let case = Case {
        docs: ONE_SENTENCE,
        ..Case::new(Model::Unavailable)
    };
    check("provider_unavailable", case).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn no_llm_answers_by_extraction() {
    let case = Case {
        docs: ONE_SENTENCE,
        ..Case::new(Model::Forbidden)
    };
    check("no_llm", case).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_without_evidence() {
    let case = Case {
        question: "What is the capital of Mongolia?",
        ..Case::says(&[])
    };
    check("no_evidence", case).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_with_verification_off() {
    const STEPS: &[Step] = &[Step::Say(FIRST), Step::Say(SECOND)];
    let case = Case {
        verify: Some(false),
        ..Case::says(STEPS)
    };
    check("unverified", case).await;
}

const ONE_OF_TWO: &[Step] = &[Step::Say(TIMEOUT)];

fn half_answered() -> Case {
    Case {
        docs: TIMEOUTS,
        question: TWO_PARTS,
        ..Case::says(ONE_OF_TWO)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_misses_what_was_asked_for() {
    let case = Case {
        slots: Some(true),
        ..half_answered()
    };
    check("missing_slot", case).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_partial_answer_that_says_what_is_missing() {
    let case = Case {
        complete: Some(true),
        ..half_answered()
    };
    check("partial", case).await;
}
