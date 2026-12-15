pub mod error;
pub mod evidence;
pub mod feedback;
pub mod gate;
pub mod handler;
pub mod retrieval;
pub mod sse;
pub mod stream;
pub mod upstream;

use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::middleware;
use axum::routing::{get, post};
use lumen_certify::{CertifyError, Enforcer};
use lumen_verify::Checker;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;

use crate::Engine;
use crate::capture::Capture;
use error::ProxyError;
use upstream::{Upstream, UpstreamKind};

pub const DEFAULT_PORT: u16 = 7702;
pub const BODY_LIMIT_BYTES: usize = 2 << 20;
pub const DEFAULT_MAX_RESPONSE_BYTES: usize = 4 << 20;
pub const DEFAULT_TIMEOUT_S: u64 = 120;
pub const DEFAULT_VERIFY_PERMITS: usize = 2;
pub const DEFAULT_MAX_QUEUE: usize = 16;
pub const ABSTENTION: &str = "I could not verify an answer to this from the provided sources.";
pub const NO_EVIDENCE_LINE: &str = "\n\n[lumen: unverified, no evidence found in the request]";
const MIN_TOKEN_CHARS: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoEvidence {
    #[default]
    Pass,
    Block,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnModelMismatch {
    #[default]
    Provisional,
    Block,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Filter,
    Annotate,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Filter => "filter",
            Self::Annotate => "annotate",
        }
    }
}

pub struct ProxyConfig {
    pub upstream: String,
    pub kind: UpstreamKind,
    pub upstream_key: Option<String>,
    pub token: String,
    pub mode: Mode,
    pub host: String,
    pub host_source: &'static str,
    pub expose: bool,
    pub allow_hosts: Vec<String>,
    pub allow_origins: Vec<String>,
    pub allow_models: Vec<String>,
    pub model: Option<String>,
    pub allow_insecure_upstream: bool,
    pub no_evidence: NoEvidence,
    pub evidence: evidence::Rule,
    pub verify_permits: usize,
    pub max_queue: usize,
    pub max_response_bytes: usize,
    pub upstream_timeout: Duration,
    pub assurance: Option<String>,
    pub enforcer: Option<Enforcer>,
    pub on_model_mismatch: OnModelMismatch,
    pub capture: Option<Capture>,
    pub engine: Option<Arc<Engine>>,
    pub retrieval: retrieval::Retrieval,
    pub on_not_found: retrieval::NotFound,
}

impl ProxyConfig {
    pub fn new(upstream: impl Into<String>, token: impl Into<String>) -> Self {
        Self {
            upstream: upstream.into(),
            kind: UpstreamKind::OpenAi,
            upstream_key: None,
            token: token.into(),
            mode: Mode::Filter,
            host: "127.0.0.1".into(),
            host_source: "the default",
            expose: false,
            allow_hosts: Vec::new(),
            allow_origins: Vec::new(),
            allow_models: Vec::new(),
            model: None,
            allow_insecure_upstream: false,
            no_evidence: NoEvidence::Pass,
            evidence: evidence::Rule::default(),
            verify_permits: DEFAULT_VERIFY_PERMITS,
            max_queue: DEFAULT_MAX_QUEUE,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
            upstream_timeout: Duration::from_secs(DEFAULT_TIMEOUT_S),
            assurance: None,
            enforcer: None,
            on_model_mismatch: OnModelMismatch::Provisional,
            capture: None,
            engine: None,
            retrieval: retrieval::Retrieval::default(),
            on_not_found: retrieval::NotFound::Pass,
        }
    }
}

pub struct ProxyState {
    pub config: ProxyConfig,
    upstream: Upstream,
    checker: Option<Arc<Checker>>,
    admission: Arc<Semaphore>,
    verify: Arc<Semaphore>,
    capacity: usize,
    verified: AtomicU64,
    writes: Mutex<Vec<JoinHandle<()>>>,
}

impl ProxyState {
    fn track(&self, write: JoinHandle<()>) {
        let mut writes = self.writes.lock().unwrap_or_else(|e| e.into_inner());
        writes.retain(|w| !w.is_finished());
        writes.push(write);
    }

    pub async fn flush(&self) -> std::io::Result<()> {
        let writes = std::mem::take(&mut *self.writes.lock().unwrap_or_else(|e| e.into_inner()));
        for write in writes {
            write.await.map_err(std::io::Error::other)?;
        }
        Ok(())
    }

    async fn close(&self) -> std::io::Result<()> {
        let writes = std::mem::take(&mut *self.writes.lock().unwrap_or_else(|e| e.into_inner()));
        for write in writes {
            write.await.map_err(std::io::Error::other)?;
        }
        let Some(store) = self.config.capture.as_ref().map(|c| c.store.clone()) else {
            return Ok(());
        };
        tokio::task::spawn_blocking(move || store.close())
            .await
            .map_err(std::io::Error::other)?
            .map_err(std::io::Error::other)
    }
}

fn is_local_host(host: &str) -> bool {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.eq_ignore_ascii_case("localhost")
        || bare.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn check_allow_host(host: &str) -> Result<(), ProxyError> {
    let bad = host.is_empty()
        || host.contains('*')
        || host.ends_with('.')
        || host.contains('@')
        || (host.contains(':') && !host.starts_with('['));
    if bad {
        return Err(ProxyError::Startup(format!(
            "--allow-host '{host}' must be a plain host name without wildcard, port, userinfo or trailing dot"
        )));
    }
    Ok(())
}

fn bind_model(enforcer: &Enforcer, model: Option<&str>) -> Result<(), CertifyError> {
    let refuse = |m: String| Err(CertifyError::Certificate(m));
    let Some(generator) = enforcer.certificate().generator.as_deref() else {
        return refuse(
            "the certificate names no generator model; reissue it with `lumen certify issue --generator ID`"
                .into(),
        );
    };
    match model {
        None => refuse(format!(
            "--certificate needs --model {generator}, the model the certificate covers"
        )),
        Some(model) if model != generator => refuse(format!(
            "--model {model} differs from the certificate's generator {generator}"
        )),
        Some(_) => Ok(()),
    }
}

impl ProxyState {
    pub fn new(mut config: ProxyConfig, checker: Option<Checker>) -> Result<Self, ProxyError> {
        let startup = |m: String| Err(ProxyError::Startup(m));
        config.token = config.token.trim().to_string();
        if config.token.chars().count() < MIN_TOKEN_CHARS {
            return startup(format!(
                "the proxy token must be at least {MIN_TOKEN_CHARS} characters"
            ));
        }
        config.upstream_key = config
            .upstream_key
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());
        if config.upstream_key.as_deref() == Some(config.token.as_str()) {
            return startup(
                "the upstream API key equals the proxy token; give the proxy its own token".into(),
            );
        }
        for host in &config.allow_hosts {
            check_allow_host(host)?;
        }
        if !is_local_host(&config.host) && (!config.expose || config.allow_hosts.is_empty()) {
            return startup(format!(
                "host '{}' (from {}) is not loopback; pass --expose and --allow-host to bind it",
                config.host, config.host_source
            ));
        }
        if let Some(enforcer) = &config.enforcer {
            bind_model(enforcer, config.model.as_deref())?;
            enforcer.check_assurance(config.assurance.as_deref())?;
        }
        if config.verify_permits == 0 {
            return startup("--permits must be at least 1".into());
        }
        if config.upstream_timeout.is_zero() || config.max_response_bytes == 0 {
            return startup("--timeout and --max-response-bytes must be at least 1".into());
        }
        let upstream = Upstream::new(
            &config.upstream,
            config.kind,
            config.upstream_key.clone(),
            config.allow_insecure_upstream,
            config.max_response_bytes,
            config.upstream_timeout,
        )?;
        if config.retrieval.max_passages == 0 || config.retrieval.budget_tokens == 0 {
            return startup("--max-passages and --budget-tokens must be at least 1".into());
        }
        match &config.engine {
            None if !config.retrieval.collections.is_empty() => {
                return startup("--collection needs the engine; none was opened".into());
            }
            None if config.on_not_found == retrieval::NotFound::Answer => {
                return startup("--on-not-found answer needs --collection".into());
            }
            Some(engine) => {
                for name in &config.retrieval.collections {
                    let collection = engine
                        .collection(name)
                        .map_err(|e| ProxyError::Startup(e.to_string()))?;
                    retrieval::check_policy(name, collection.llm_policy, upstream.is_local())?;
                }
            }
            None => {}
        }
        let capacity = config.verify_permits + config.max_queue;
        Ok(Self {
            upstream,
            checker: checker.map(Arc::new),
            admission: Arc::new(Semaphore::new(capacity)),
            verify: Arc::new(Semaphore::new(config.verify_permits)),
            capacity,
            verified: AtomicU64::new(0),
            writes: Mutex::default(),
            config,
        })
    }

    pub fn verified(&self) -> u64 {
        self.verified.load(Ordering::Relaxed)
    }

    pub fn admitted(&self) -> usize {
        self.capacity - self.admission.available_permits()
    }

    pub fn upstream_origin(&self) -> String {
        self.upstream.origin()
    }
}

pub fn router(state: Arc<ProxyState>) -> Router {
    Router::new()
        .route("/v1/chat/completions", post(handler::chat))
        .route("/v1/models", get(handler::models))
        .route("/v1/feedback", post(feedback::claims))
        .route("/healthz", get(|| async { "ok" }))
        .fallback(handler::not_found)
        .method_not_allowed_fallback(handler::method_not_allowed)
        .layer(middleware::from_fn_with_state(state.clone(), gate::gate))
        .with_state(state)
}

pub async fn serve(state: Arc<ProxyState>, listener: TcpListener) -> std::io::Result<()> {
    serve_until(state, listener, crate::api::shutdown_signal()).await
}

pub async fn serve_until(
    state: Arc<ProxyState>,
    listener: TcpListener,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let served = axum::serve(listener, router(state.clone()))
        .with_graceful_shutdown(shutdown)
        .await;
    let closed = state.close().await;
    served.and(closed)
}
