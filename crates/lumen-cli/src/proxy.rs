use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::ValueEnum;
use lumen_certify::{Binding, CertificateFile, Enforcer};
use lumen_server::capture::Capture;
use lumen_server::proxy::error::ProxyError;
use lumen_server::proxy::evidence::Rule;
use lumen_server::proxy::gate::{TOKEN_ENV, outside_profile_warning, resolve_token, rotate_token};
use lumen_server::proxy::handler::{Inspection, inspect};
use lumen_server::proxy::retrieval::{
    DEFAULT_BUDGET_TOKENS, DEFAULT_MAX_PASSAGES, NotFound, Retrieval, parse_collections,
};
use lumen_server::proxy::upstream::{UpstreamKind, key_from_env};
use lumen_server::proxy::{
    DEFAULT_MAX_QUEUE, DEFAULT_MAX_RESPONSE_BYTES, DEFAULT_PORT, DEFAULT_TIMEOUT_S,
    DEFAULT_VERIFY_PERMITS, Mode as ProxyMode, NoEvidence, OnModelMismatch as ProxyMismatch,
    ProxyConfig, ProxyState,
};
use lumen_server::{Engine, ServerConfig};
use lumen_store::Store;
use lumen_verify::Checker;
use lumen_verify::format::PassageInput;
use serde_json::{Value, json};

use crate::verify::{INPUT_ERROR, certificate_refusal};

const HOST_ENV: &str = "LUMEN_HOST";
pub const NO_EVIDENCE: u8 = 10;
pub const PASS_THROUGH: u8 = 11;
const EVIDENCE_DEFAULT: &str = "tool,system,context";
const EVIDENCE_HELP: &str = "Messages that count as evidence, comma separated: tool, system, context (tagged or headed blocks in the last user message), user (the whole last user message) or all";

#[derive(Clone, Copy, ValueEnum)]
pub enum Kind {
    Openai,
    Azure,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Mode {
    Filter,
    Annotate,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum OnNoEvidence {
    Pass,
    Block,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum OnNotFound {
    Pass,
    Answer,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Assurance {
    Standard,
    High,
    Exact,
}

impl Assurance {
    fn name(self) -> Option<String> {
        match self {
            Self::Standard => None,
            Self::High => Some("high".into()),
            Self::Exact => Some("exact".into()),
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub enum OnModelMismatch {
    Provisional,
    Block,
}

#[derive(clap::Subcommand)]
pub enum Action {
    #[command(about = "Print the proxy token on stdout, or replace it with --rotate")]
    Token {
        #[arg(long, help = "Write a new random token and print it")]
        rotate: bool,
        #[arg(
            long,
            help = "File that holds the proxy token [default: LUMEN_PROXY_TOKEN, else <data>/proxy.token]"
        )]
        token_file: Option<PathBuf>,
    },
    #[command(
        about = "Show the evidence and pass-through reason one chat request gets, without calling the upstream; exit 0 evidence, 10 no evidence, 11 other pass-through, 2 bad input"
    )]
    Check {
        #[arg(long, help = "JSON chat request [default: stdin]")]
        request: Option<PathBuf>,
        #[arg(long, default_value = EVIDENCE_DEFAULT, help = EVIDENCE_HELP)]
        evidence: Rule,
    },
}

#[derive(clap::Args)]
#[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
pub struct Args {
    #[command(subcommand)]
    action: Option<Action>,
    #[arg(
        long,
        required = true,
        help = "Base URL of the OpenAI-compatible upstream, e.g. https://api.openai.com/v1"
    )]
    upstream: Option<String>,
    #[arg(
        long,
        value_enum,
        default_value = "openai",
        help = "Upstream API flavour"
    )]
    kind: Kind,
    #[arg(
        long,
        value_enum,
        default_value = "filter",
        help = "filter replaces unsupported sentences before the reply leaves the proxy; annotate keeps the upstream reply and adds a lumen verdict"
    )]
    mode: Mode,
    #[arg(long, short, default_value_t = DEFAULT_PORT, help = "Port to listen on")]
    port: u16,
    #[arg(long, help = "Address to bind [default: LUMEN_HOST, else 127.0.0.1]")]
    host: Option<String>,
    #[arg(long, help = "Allow a non-loopback bind; needs --allow-host")]
    expose: bool,
    #[arg(
        long = "allow-host",
        help = "Extra Host header name to accept, repeatable"
    )]
    allow_hosts: Vec<String>,
    #[arg(long = "allow-origin", help = "Browser Origin to accept, repeatable")]
    allow_origins: Vec<String>,
    #[arg(
        long = "allow-model",
        help = "Model a client may request, repeatable [default: any]"
    )]
    allow_models: Vec<String>,
    #[arg(long, help = "Pin every request to this model")]
    model: Option<String>,
    #[arg(
        long,
        help = "Environment variable that holds the upstream API key [default: LUMEN_UPSTREAM_API_KEY]"
    )]
    upstream_key_env: Option<String>,
    #[arg(
        long,
        help = "File that holds the proxy token [default: LUMEN_PROXY_TOKEN, else <data>/proxy.token]"
    )]
    token_file: Option<PathBuf>,
    #[arg(long, help = "Allow a plain-http upstream that is not loopback")]
    allow_insecure_upstream: bool,
    #[arg(
        long,
        value_enum,
        default_value = "pass",
        help = "pass marks replies without evidence unverified; block refuses them with 422"
    )]
    no_evidence: OnNoEvidence,
    #[arg(long, default_value = EVIDENCE_DEFAULT, help = EVIDENCE_HELP)]
    evidence: Rule,
    #[arg(
        long = "collection",
        env = "LUMEN_PROXY_COLLECTIONS",
        value_delimiter = ',',
        help = "Collection to search for every request before the upstream is called, repeatable; the best passages are added to the last user message and verified against. A request can override it with the X-Lumen-Collections header or metadata.lumen_collections"
    )]
    collections: Vec<String>,
    #[arg(
        long,
        env = "LUMEN_PROXY_MAX_PASSAGES",
        default_value_t = DEFAULT_MAX_PASSAGES,
        help = "Most retrieved passages added to a request"
    )]
    max_passages: usize,
    #[arg(
        long,
        env = "LUMEN_PROXY_BUDGET_TOKENS",
        default_value_t = DEFAULT_BUDGET_TOKENS,
        help = "Token budget for the retrieved passages added to a request"
    )]
    budget_tokens: usize,
    #[arg(
        long,
        value_enum,
        env = "LUMEN_PROXY_ON_NOT_FOUND",
        default_value = "pass",
        help = "When the collections hold nothing relevant and the request brings no evidence: pass lets the upstream answer and marks it unverified; answer replies not found without calling the upstream"
    )]
    on_not_found: OnNotFound,
    #[arg(long, default_value_t = DEFAULT_VERIFY_PERMITS, help = "Replies verified at the same time")]
    permits: usize,
    #[arg(long, default_value_t = DEFAULT_MAX_QUEUE, help = "Requests waiting beyond the permits before 503")]
    queue: usize,
    #[arg(long, default_value_t = DEFAULT_MAX_RESPONSE_BYTES, help = "Largest upstream reply read, in bytes")]
    max_response_bytes: usize,
    #[arg(long, default_value_t = DEFAULT_TIMEOUT_S, help = "Upstream and verify timeout in seconds")]
    timeout: u64,
    #[arg(
        long,
        value_enum,
        default_value = "standard",
        help = "standard checks entailment with the verifier model; high escalates unsure sentences to the cascade model; exact keeps only verbatim quotes and loads no model"
    )]
    assurance: Assurance,
    #[arg(
        long,
        help = "Certificate from `lumen certify issue --generator`; releases only sentences above its threshold and needs --model set to its generator"
    )]
    certificate: Option<PathBuf>,
    #[arg(
        long,
        value_enum,
        default_value = "provisional",
        help = "When the upstream answers with another model than the certificate covers: provisional releases the uncertified text with a notice; block refuses with 502 where nothing was streamed yet"
    )]
    on_model_mismatch: OnModelMismatch,
    #[arg(long, help = "Verifier model id [default: pipeline.verify.model]")]
    backend: Option<String>,
}

pub async fn run(mut args: Args, config: &ServerConfig) -> Result<u8> {
    match args.action.take() {
        Some(Action::Token { rotate, token_file }) => {
            token(rotate, token_file.as_deref(), &config.data_dir)
        }
        Some(Action::Check { request, evidence }) => Ok(check(request.as_deref(), &evidence)),
        None => serve(args, config).await,
    }
}

fn token(rotate: bool, file: Option<&Path>, data_dir: &Path) -> Result<u8> {
    let env = std::env::var(TOKEN_ENV)
        .ok()
        .filter(|v| !v.trim().is_empty());
    let token = match (rotate, file, env) {
        (true, None, Some(_)) => bail!(
            "{TOKEN_ENV} is set and the proxy reads its token from there; change that variable instead"
        ),
        (true, file, _) => rotate_token(file, data_dir)?,
        (false, file, env) => resolve_token(file, env, data_dir)?,
    };
    match &token.path {
        Some(path) => eprintln!("proxy token file: {}", path.display()),
        None => eprintln!("proxy token read from {TOKEN_ENV}"),
    }
    warn_outside_profile(token.path.as_deref());
    println!("{}", token.value);
    Ok(0)
}

fn check(request: Option<&Path>, rule: &Rule) -> u8 {
    let raw = match request {
        Some(path) => {
            std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
        }
        None => std::io::read_to_string(std::io::stdin()).context("cannot read stdin"),
    };
    let inspected = raw.and_then(|raw| {
        let body: Value = serde_json::from_str(&raw).context("the request is not JSON")?;
        Ok(inspect(&body, rule)?)
    });
    let Inspection { evidence, reason } = match inspected {
        Ok(inspection) => inspection,
        Err(e) => {
            eprintln!("error: {e:#}");
            return INPUT_ERROR;
        }
    };
    let passages: Vec<Value> = evidence
        .passages
        .iter()
        .enumerate()
        .map(|(i, passage)| {
            let (id, text) = match passage {
                PassageInput::Passage(p) => (p.id.clone(), &p.text),
                PassageInput::Text(text) => ((i + 1).to_string(), text),
            };
            json!({ "id": id, "chars": text.chars().count() })
        })
        .collect();
    let report = json!({
        "verify": reason.is_none(),
        "reason": reason,
        "evidence": evidence.counts,
        "passages": passages,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&report).unwrap_or_default()
    );
    match reason {
        None => 0,
        Some("no_evidence") => NO_EVIDENCE,
        Some(_) => PASS_THROUGH,
    }
}

fn warn_outside_profile(path: Option<&Path>) {
    if !cfg!(windows) {
        return;
    }
    let profile = std::env::var_os("USERPROFILE").map(PathBuf::from);
    if let Some(warning) = path.and_then(|p| outside_profile_warning(p, profile.as_deref())) {
        eprintln!("{warning}");
    }
}

async fn serve(args: Args, config: &ServerConfig) -> Result<u8> {
    let Some(upstream) = args.upstream else {
        bail!("--upstream is required");
    };
    let upstream_key = key_from_env(args.upstream_key_env.as_deref(), |n| std::env::var(n).ok())?;
    let token = resolve_token(
        args.token_file.as_deref(),
        std::env::var(TOKEN_ENV).ok(),
        &config.data_dir,
    )?;
    announce_token(token.path.as_deref(), token.created, &token.value);
    warn_outside_profile(token.path.as_deref());
    let (host, host_source) = match (args.host, std::env::var(HOST_ENV).ok()) {
        (Some(host), _) => (host, "--host"),
        (None, Some(host)) => (host, HOST_ENV),
        (None, None) => ("127.0.0.1".to_string(), "the default"),
    };
    let certificate = match args.certificate.as_deref().map(CertificateFile::load) {
        Some(Err(e)) => return Ok(certificate_refusal(&e)),
        Some(Ok(file)) => Some(file),
        None => None,
    };
    let cascade = config.pipeline.verify.cascade.clone().unwrap_or_default();
    let escalation_model = cascade.model.clone();
    let policy = crate::verify::policy(config.no_llm);
    let checker = if args.assurance == Assurance::Exact && certificate.is_none() {
        None
    } else {
        let id = args
            .backend
            .unwrap_or_else(|| config.pipeline.verify.model.clone());
        let (verifier, sha256) = crate::verify::open(&id, &config.models_dir, policy).await?;
        Some(Checker {
            glossary: config.glossary.clone(),
            escalation: Some(crate::verify::escalation(
                cascade,
                &config.models_dir,
                policy,
            )),
            ..Checker::new(verifier, sha256)
        })
    };
    let enforcer = match (certificate, &checker) {
        (Some(file), Some(checker)) => {
            let escalation_sha256 =
                lumen_models::weights_sha256(&escalation_model, &config.models_dir)
                    .await
                    .ok()
                    .flatten();
            let running =
                Binding::of(&checker.info(file.binding.assurance.as_deref(), escalation_sha256));
            match Enforcer::new(file, &running) {
                Ok(enforcer) => Some(enforcer),
                Err(e) => return Ok(certificate_refusal(&e)),
            }
        }
        _ => None,
    };
    let collections = parse_collections(&args.collections.join(","))?;
    let engine = if collections.is_empty() {
        None
    } else {
        Some(Engine::new(config.clone())?)
    };
    let capture = if config.capture_verify {
        let store = match &engine {
            Some(engine) => engine.store.clone(),
            None => {
                let store = Arc::new(Store::open(&config.db_path())?);
                store.set_retention_days(config.retention_days);
                store.apply_retention(lumen_core::now_ms())?;
                Store::keep_leases(&store, Duration::from_secs(10));
                store
            }
        };
        Some(Capture {
            store,
            sampling: config.sampling,
        })
    } else {
        None
    };
    let proxy = ProxyConfig {
        capture,
        engine,
        retrieval: Retrieval {
            collections,
            max_passages: args.max_passages,
            budget_tokens: args.budget_tokens,
        },
        on_not_found: match args.on_not_found {
            OnNotFound::Pass => NotFound::Pass,
            OnNotFound::Answer => NotFound::Answer,
        },
        kind: match args.kind {
            Kind::Openai => UpstreamKind::OpenAi,
            Kind::Azure => UpstreamKind::Azure,
        },
        upstream_key,
        mode: match args.mode {
            Mode::Filter => ProxyMode::Filter,
            Mode::Annotate => ProxyMode::Annotate,
        },
        host: host.clone(),
        host_source,
        expose: args.expose,
        allow_hosts: args.allow_hosts,
        allow_origins: args.allow_origins,
        allow_models: args.allow_models,
        model: args.model,
        allow_insecure_upstream: args.allow_insecure_upstream,
        evidence: args.evidence,
        no_evidence: match args.no_evidence {
            OnNoEvidence::Pass => NoEvidence::Pass,
            OnNoEvidence::Block => NoEvidence::Block,
        },
        verify_permits: args.permits,
        max_queue: args.queue,
        max_response_bytes: args.max_response_bytes,
        upstream_timeout: Duration::from_secs(args.timeout),
        assurance: args.assurance.name(),
        enforcer,
        on_model_mismatch: match args.on_model_mismatch {
            OnModelMismatch::Provisional => ProxyMismatch::Provisional,
            OnModelMismatch::Block => ProxyMismatch::Block,
        },
        ..ProxyConfig::new(upstream, token.value)
    };
    let state = match ProxyState::new(proxy, checker) {
        Ok(state) => Arc::new(state),
        Err(ProxyError::Certificate(e)) => return Ok(certificate_refusal(&e)),
        Err(e) => return Err(e.into()),
    };
    let listener = tokio::net::TcpListener::bind((host.as_str(), args.port)).await?;
    let addr = listener.local_addr()?;
    eprintln!(
        "lumen proxy ({}) on http://{addr}/v1 -> {}",
        state.config.mode.name(),
        state.upstream_origin()
    );
    lumen_server::proxy::serve(state, listener).await?;
    Ok(0)
}

fn announce_token(path: Option<&Path>, created: bool, value: &str) {
    match (path, created) {
        (Some(path), true) => {
            eprintln!("proxy token created at {}", path.display());
            eprintln!("proxy token: {value}");
        }
        (Some(path), false) => eprintln!("proxy token read from {}", path.display()),
        (None, _) => eprintln!("proxy token read from {TOKEN_ENV}"),
    }
}
