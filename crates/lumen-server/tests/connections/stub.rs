use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use lumen_core::config::PipelineConfig;
use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_core::{Error, Result};
use lumen_llm::ProviderConfig;
use lumen_server::secrets::{Secret, SecretStore, Secrets};
use lumen_server::{Engine, ServerConfig};
use lumen_store::SecretRef;
use serde_json::{Value, json};
use tokio::sync::{Notify, Semaphore};
use tower::ServiceExt;

pub const KEY: &str = "Marked-Key-7F3a9C51e2D84b06";
pub const SENTENCE: &str = "When the owner goes out of scope, the value will be dropped. [S1]";

#[derive(Clone, Default)]
pub struct Model {
    pub asked: Arc<Mutex<Vec<String>>>,
    pub waits: Option<Arc<Notify>>,
    pub test_waits: Arc<Mutex<Option<Arc<Semaphore>>>>,
    pub out_of_order: Arc<AtomicBool>,
    pub breaks: bool,
}

impl Model {
    pub fn count(&self) -> usize {
        self.asked.lock().unwrap().len()
    }

    pub async fn asked_after(&self, before: usize) {
        let asked = async {
            while self.count() == before {
                tokio::task::yield_now().await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), asked)
            .await
            .unwrap();
    }

    pub async fn start(&self) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let app = Router::new()
            .route("/v1/chat/completions", post(answer))
            .with_state(self.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        url
    }
}

fn piece(text: &str) -> String {
    let event = json!({"choices": [{"index": 0, "delta": {"content": text}}]});
    format!("data: {event}\n\n")
}

async fn answer(
    State(model): State<Model>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let sent = headers
        .get("authorization")
        .map_or("", |v| v.to_str().unwrap())
        .to_string();
    model.asked.lock().unwrap().push(body.to_string());
    if !sent.is_empty() && sent != format!("Bearer {KEY}") {
        let said = format!("Incorrect API key provided: {sent}");
        let error = json!({"error": {"message": said}});
        return (StatusCode::UNAUTHORIZED, Json(error)).into_response();
    }
    if model.out_of_order.load(Ordering::SeqCst) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let question = body.to_string().contains("<sources>");
    let test_gate = model.test_waits.lock().unwrap().clone();
    if let Some(gate) = test_gate.filter(|_| !question) {
        let _ = gate.acquire().await.unwrap();
    }
    if question && model.breaks {
        let error = json!({"error": {"message": format!("no answer for {sent}")}});
        return (StatusCode::FORBIDDEN, Json(error)).into_response();
    }
    let stream = async_stream::stream! {
        let (first, rest) = SENTENCE.split_at(20);
        yield Ok::<_, std::convert::Infallible>(piece(first));
        if let Some(gate) = model.waits.filter(|_| question) {
            gate.notified().await;
        }
        yield Ok(format!("{}data: [DONE]\n\n", piece(rest)));
    };
    Body::from_stream(stream).into_response()
}

#[derive(Clone, Default)]
pub struct Keychain {
    pub kept: Arc<Mutex<HashMap<SecretRef, Secret>>>,
    pub used_on: Arc<Mutex<Vec<ThreadId>>>,
    pub longest: Option<usize>,
}

impl Keychain {
    fn open(&self) -> std::sync::MutexGuard<'_, HashMap<SecretRef, Secret>> {
        self.used_on
            .lock()
            .unwrap()
            .push(std::thread::current().id());
        self.kept.lock().unwrap()
    }
}

impl SecretStore for Keychain {
    fn save(&self, name: &SecretRef, secret: &Secret) -> Result<()> {
        if self.longest.is_some_and(|n| secret.expose().len() > n) {
            return Err(Error::Invalid("the key is too long".into()));
        }
        self.open().insert(name.clone(), secret.clone());
        Ok(())
    }

    fn read(&self, name: &SecretRef) -> Result<Option<Secret>> {
        Ok(self.open().get(name).cloned())
    }

    fn remove(&self, name: &SecretRef) -> Result<bool> {
        Ok(self.open().remove(name).is_some())
    }
}

pub fn provider(name: &str, url: &str) -> ProviderConfig {
    ProviderConfig::openai(name.into(), url.into(), "m".into())
}

pub fn open(
    dir: &Path,
    providers: Vec<ProviderConfig>,
    keychain: &Keychain,
    tweak: impl FnOnce(&mut ServerConfig),
) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    let mut config = ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers,
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 6000,
        latency_budget_ms: 20_000,
        no_llm: false,
        verify_open: false,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling: Default::default(),
        capture_verify: true,
        retention_days: 90,
        review: Default::default(),
        consolidation: Default::default(),
    };
    tweak(&mut config);
    let engine = Engine::new(config).unwrap();
    let secrets = Secrets::with_keychain(Box::new(keychain.clone()));
    assert!(engine.secrets.set(secrets).is_ok());
    engine
}

pub async fn fill(engine: &Arc<Engine>, policy: LlmPolicy) {
    let docs = engine.store.create_collection("docs", policy).unwrap();
    let text = "# Ownership\n\nEach value in Rust has an owner. When the owner goes out of scope, the value will be dropped.";
    let doc = SourceDoc {
        uri: "ownership.md".into(),
        title: "ownership.md".into(),
        kind: DocKind::Markdown,
        language: None,
        text: text.into(),
    };
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(&docs, vec![doc].into(), &pipeline, |_, _| {})
        .await
        .unwrap();
}

pub async fn send(
    engine: &Arc<Engine>,
    method: &str,
    path: &str,
    body: &str,
    token: Option<&str>,
) -> (StatusCode, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("host", "localhost")
        .header("content-type", "application/json");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

pub async fn call(
    engine: &Arc<Engine>,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let (status, text) = send(engine, method, path, &body.to_string(), None).await;
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

pub async fn ask(engine: &Arc<Engine>, provider: Option<&str>) -> Vec<Value> {
    let body = json!({
        "collection": "docs",
        "query": "What happens when the owner goes out of scope?",
        "provider": provider,
        "stream": false,
    });
    let (status, events) = call(engine, "POST", "/v1/query", body).await;
    assert_eq!(status, StatusCode::OK, "{events}");
    events.as_array().unwrap().clone()
}

pub fn event<'a>(events: &'a [Value], kind: &str) -> Option<&'a Value> {
    events.iter().find(|e| e["type"] == kind)
}
