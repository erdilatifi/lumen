use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use clap::ValueEnum;
use lumen_server::ServerConfig;
use lumen_server::proxy::gate::{TOKEN_ENV, resolve_token};
use lumen_server::proxy::upstream::{UpstreamKind, key_from_env};
use lumen_server::proxy::{
    DEFAULT_MAX_QUEUE, DEFAULT_MAX_RESPONSE_BYTES, DEFAULT_PORT, DEFAULT_TIMEOUT_S,
    DEFAULT_VERIFY_PERMITS, NoEvidence, ProxyConfig, ProxyState,
};
use lumen_verify::Checker;

const HOST_ENV: &str = "LUMEN_HOST";

#[derive(Clone, Copy, ValueEnum)]
pub enum Kind {
    Openai,
    Azure,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Mode {
    Filter,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum OnNoEvidence {
    Pass,
    Block,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Assurance {
    Standard,
    Exact,
}

#[derive(clap::Args)]
pub struct Args {
    #[arg(
        long,
        help = "Base URL of the OpenAI-compatible upstream, e.g. https://api.openai.com/v1"
    )]
    upstream: String,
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
        help = "filter replaces unsupported sentences before the reply leaves the proxy"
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
        help = "standard checks entailment with the verifier model; exact keeps only verbatim quotes and loads no model"
    )]
    assurance: Assurance,
    #[arg(long, help = "Verifier model id [default: pipeline.verify.model]")]
    backend: Option<String>,
}

pub async fn run(args: Args, config: &ServerConfig) -> Result<()> {
    let Mode::Filter = args.mode;
    let upstream_key = key_from_env(args.upstream_key_env.as_deref(), |n| std::env::var(n).ok())?;
    let token = resolve_token(
        args.token_file.as_deref(),
        std::env::var(TOKEN_ENV).ok(),
        &config.data_dir,
    )?;
    announce_token(token.path.as_deref(), token.created, &token.value);
    let (host, host_source) = match (args.host, std::env::var(HOST_ENV).ok()) {
        (Some(host), _) => (host, "--host"),
        (None, Some(host)) => (host, HOST_ENV),
        (None, None) => ("127.0.0.1".to_string(), "the default"),
    };
    let checker = match args.assurance {
        Assurance::Exact => None,
        Assurance::Standard => {
            let id = args
                .backend
                .unwrap_or_else(|| config.pipeline.verify.model.clone());
            let (verifier, sha256) = crate::verify::open(&id, &config.models_dir).await?;
            Some(Checker {
                glossary: config.glossary.clone(),
                ..Checker::new(verifier, sha256)
            })
        }
    };
    let proxy = ProxyConfig {
        kind: match args.kind {
            Kind::Openai => UpstreamKind::OpenAi,
            Kind::Azure => UpstreamKind::Azure,
        },
        upstream_key,
        host: host.clone(),
        host_source,
        expose: args.expose,
        allow_hosts: args.allow_hosts,
        allow_origins: args.allow_origins,
        allow_models: args.allow_models,
        model: args.model,
        allow_insecure_upstream: args.allow_insecure_upstream,
        no_evidence: match args.no_evidence {
            OnNoEvidence::Pass => NoEvidence::Pass,
            OnNoEvidence::Block => NoEvidence::Block,
        },
        verify_permits: args.permits,
        max_queue: args.queue,
        max_response_bytes: args.max_response_bytes,
        upstream_timeout: Duration::from_secs(args.timeout),
        ..ProxyConfig::new(args.upstream, token.value)
    };
    let state = Arc::new(ProxyState::new(proxy, checker)?);
    let listener = tokio::net::TcpListener::bind((host.as_str(), args.port)).await?;
    let addr = listener.local_addr()?;
    eprintln!(
        "lumen proxy (filter) on http://{addr}/v1 -> {}",
        state.upstream_origin()
    );
    lumen_server::proxy::serve(state, listener).await?;
    Ok(())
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
