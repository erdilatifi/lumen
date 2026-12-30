use crate::decode::count_line;
use crate::meter::{Call, Meter, Tally, input_estimate};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

mod connection;
mod turn;

pub use connection::{Connection, Reach};
pub use turn::{TurnGeneration, TurnStream};

use bytes::{Bytes, BytesMut};
use futures::stream::{BoxStream, FuturesUnordered, Stream, StreamExt};
use lumen_core::types::{LlmPolicy, ModelOffer};
use lumen_core::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use zeroize::Zeroizing;

use crate::breaker::{Breaker, BreakerState};
use crate::cache::GenerationCache;
use crate::capability::{Problem, read_body, refusal, unsent};
use crate::content::Content;
use crate::decode::carries_call;
use crate::same_machine::{Lookup, Only, is_same_machine, loopback, system_lookup};
use crate::wire::{ProviderKind, StreamLine};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    pub name: String,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub api_key_env: Option<String>,
    #[serde(default)]
    pub local: Option<bool>,
    #[serde(default = "default_concurrency")]
    pub max_concurrency: usize,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    #[serde(default)]
    pub kind: ProviderKind,
    #[serde(default)]
    pub api_version: Option<String>,
    #[serde(default)]
    pub named_only: bool,
    #[serde(default)]
    pub openai_effort: BTreeMap<String, String>,
    #[serde(default)]
    pub openai_address: Option<String>,
}

impl ProviderConfig {
    pub fn openai(name: String, base_url: String, model: String) -> Self {
        Self {
            name,
            base_url,
            model,
            api_key_env: None,
            local: None,
            max_concurrency: default_concurrency(),
            timeout_secs: default_timeout(),
            kind: ProviderKind::Openai,
            api_version: None,
            named_only: false,
            openai_effort: BTreeMap::new(),
            openai_address: None,
        }
    }

    pub fn is_local(&self) -> bool {
        self.local.unwrap_or_else(|| is_local_url(&self.base_url))
    }
}

fn default_concurrency() -> usize {
    4
}

fn default_timeout() -> u64 {
    60
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: Content,
}

impl Message {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: Content::Text(content.into()),
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: Content::Text(content.into()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub messages: Vec<Message>,
    pub model: Option<String>,
    pub max_tokens: u32,
    pub temperature: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderStatus {
    #[serde(skip)]
    pub id: String,
    #[serde(skip)]
    pub connection: bool,
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub local: bool,
    pub named_only: bool,
    pub has_key: bool,
    pub available: bool,
    pub breaker: BreakerState,
}

struct Provider {
    id: String,
    connection: bool,
    config: ProviderConfig,
    api_key: Option<Zeroizing<String>>,
    local: bool,
    has_answered: AtomicBool,
    refuses_stream_options: AtomicBool,
    breaker: Breaker,
    permits: Arc<Semaphore>,
    http: reqwest::Client,
    judge: Option<JudgeRoute>,
}

struct JudgeRoute {
    same_machine: reqwest::Client,
    lookup: Lookup,
}

impl Provider {
    fn new(config: ProviderConfig, local: bool, judge: Option<Lookup>) -> Result<Self> {
        let api_key = config
            .api_key_env
            .as_deref()
            .and_then(|v| std::env::var(v).ok())
            .filter(|k| !k.is_empty())
            .map(Zeroizing::new);
        let builder = || http_builder(local).timeout(Duration::from_secs(config.timeout_secs));
        let http = if local {
            builder().no_proxy()
        } else {
            builder()
        }
        .build()
        .map_err(client_error)?;
        let judge = judge
            .map(|lookup| {
                builder()
                    .no_proxy()
                    .dns_resolver(Arc::new(Only {
                        allowed: loopback,
                        lookup,
                    }))
                    .build()
                    .map(|same_machine| JudgeRoute {
                        same_machine,
                        lookup,
                    })
                    .map_err(client_error)
            })
            .transpose()?;
        Ok(Self {
            id: config.name.clone(),
            connection: false,
            has_answered: AtomicBool::new(false),
            refuses_stream_options: AtomicBool::new(false),
            permits: Arc::new(Semaphore::new(config.max_concurrency.max(1))),
            http,
            judge,
            breaker: Breaker::new(5, Duration::from_secs(30)),
            api_key,
            local,
            config,
        })
    }

    fn connected_unprobed(&self) -> bool {
        self.api_key.is_some() || (self.config.api_key_env.is_none() && !self.local)
    }

    fn needs_probe(&self) -> bool {
        self.local && self.config.api_key_env.is_none() && self.api_key.is_none()
    }

    fn lacks_key(&self) -> bool {
        self.config.api_key_env.is_some() && self.api_key.is_none()
    }

    fn answers_to(&self, name: &str) -> bool {
        self.id == name
            || (!self.config.named_only && (name == "default" || self.config.name == name))
    }

    async fn is_there(&self) -> bool {
        self.connection
            || !self.needs_probe()
            || self.has_answered.load(Ordering::Relaxed)
            || listening(&self.config.base_url).await
    }

    fn reads_here(&self, model: Option<&str>) -> bool {
        self.local && !runs_in_the_cloud(model.unwrap_or(&self.config.model))
    }

    fn offer(&self) -> ModelOffer {
        ModelOffer {
            provider: self.id.clone(),
            name: self.config.name.clone(),
            model: self.config.model.clone(),
            local: self.reads_here(None),
        }
    }

    async fn explain(&self, outcome: reqwest::Result<reqwest::Response>, url: &str) -> Error {
        let name = &self.config.name;
        Error::Upstream(match outcome {
            Ok(response) => {
                let status = response.status();
                let body = read_body(response).await.unwrap_or_default();
                return self.turned_down(status, &body);
            }
            Err(error) if error.is_timeout() => format!("{name}: {}", Problem::TooSlow),
            Err(error) => format!("{name}: {}", unsent(&error, url)),
        })
    }

    fn turned_down(&self, status: reqwest::StatusCode, body: &[u8]) -> Error {
        let problem = match refusal(status, &String::from_utf8_lossy(body)) {
            Problem::Refused => "The provider refused this request.".into(),
            problem => problem.to_string(),
        };
        Error::Upstream(format!(
            "{}: {problem} (HTTP {})",
            self.config.name,
            status.as_u16()
        ))
    }

    async fn route(&self, policy: LlmPolicy, model: &str) -> Result<&reqwest::Client> {
        let Some(judge) = &self.judge else {
            return Ok(&self.http);
        };
        let same_machine = is_same_machine(&self.config.base_url, judge.lookup).await;
        let may_leave = policy == LlmPolicy::RemoteAllowed;
        if same_machine && (may_leave || !runs_in_the_cloud(model)) {
            return Ok(&judge.same_machine);
        }
        if may_leave {
            return Ok(&self.http);
        }
        Err(Error::Policy(format!(
            "collection policy is {} and judge '{}' is not on this machine",
            policy.as_str(),
            self.config.name
        )))
    }
}

pub(crate) fn http_builder(local: bool) -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(if local {
            Duration::from_millis(300)
        } else {
            Duration::from_secs(5)
        })
}

fn runs_in_the_cloud(model: &str) -> bool {
    let model = model.to_ascii_lowercase();
    model.ends_with("-cloud") || model.ends_with(":cloud")
}

fn unknown_provider(name: &str) -> Error {
    Error::Config(format!("no LLM provider named '{name}'"))
}

const LARGEST_REPLY: usize = 64 << 20;
pub(crate) const REPLY_TOO_LARGE: &str = "the reply is too large";

const PROBE: Duration = Duration::from_secs(1);

async fn listening(base_url: &str) -> bool {
    let Ok(url) = url::Url::parse(base_url) else {
        return false;
    };
    let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
        return false;
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let established = async {
        let Ok(addresses) = tokio::net::lookup_host((host, port)).await else {
            return false;
        };
        let mut attempts: FuturesUnordered<_> = addresses.map(TcpStream::connect).collect();
        while let Some(attempt) = attempts.next().await {
            if attempt.is_ok() {
                return true;
            }
        }
        false
    };
    tokio::time::timeout(PROBE, established)
        .await
        .unwrap_or(false)
}

pub type TokenStream = BoxStream<'static, Result<String>>;

pub struct Generation {
    pub tokens: TokenStream,
    pub served: Served,
}

#[derive(Debug, Clone, Default)]
pub struct Served {
    id: String,
    connection: bool,
    name: String,
    model: String,
}

impl Served {
    fn by(provider: &Provider, model: &str) -> Self {
        Self {
            id: provider.id.clone(),
            connection: provider.connection,
            name: provider.config.name.clone(),
            model: model.into(),
        }
    }

    pub fn label(&self) -> String {
        format!("{}/{}", self.name, self.model)
    }
}

pub struct LlmClient {
    providers: Vec<Arc<Provider>>,
    connections: RwLock<Vec<Arc<Provider>>>,
    cache: GenerationCache,
    retries: u32,
    no_llm: bool,
    meter: Option<Arc<dyn Meter>>,
}

pub fn is_local_url(url: &str) -> bool {
    url::Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str().map(|h| {
                matches!(
                    h,
                    "localhost" | "127.0.0.1" | "[::1]" | "::1" | "host.docker.internal"
                )
            })
        })
        .unwrap_or(false)
}

fn up(e: impl std::fmt::Display) -> Error {
    Error::Upstream(e.to_string())
}

const MAX_LINE_BYTES: usize = 32 * 1024 * 1024;
const COUNTS_WAIT: Duration = Duration::from_secs(2);

pub(crate) type LineStream = BoxStream<'static, Result<String>>;

pub(crate) fn lines<E: std::fmt::Display + Send>(
    bytes: impl Stream<Item = std::result::Result<Bytes, E>> + Send + 'static,
    largest: usize,
    permit: impl Send + 'static,
) -> LineStream {
    async_stream::try_stream! {
        let _permit = permit;
        let mut bytes = Box::pin(bytes);
        let mut buffer = BytesMut::new();
        let (mut received, mut searched) = (0, 0);
        while let Some(chunk) = bytes.next().await {
            let chunk = chunk.map_err(up)?;
            received += chunk.len();
            if received > largest {
                Err(Error::Upstream(REPLY_TOO_LARGE.into()))?;
            }
            buffer.extend_from_slice(&chunk);
            while let Some(found) = buffer[searched..].iter().position(|&b| b == b'\n') {
                let line = buffer.split_to(searched + found + 1);
                searched = 0;
                yield String::from_utf8_lossy(&line).into_owned();
            }
            searched = buffer.len();
            if searched > MAX_LINE_BYTES {
                Err(Error::Upstream("the reply has a line that does not end".into()))?;
            }
            tokio::task::consume_budget().await;
        }
        if !buffer.is_empty() {
            yield String::from_utf8_lossy(&buffer).into_owned();
        }
    }
    .boxed()
}

fn hide_key(message: &str, key: Option<&str>) -> String {
    let Some(key) = key.map(str::trim).filter(|k| !k.is_empty()) else {
        return message.into();
    };
    let (searched, key) = (message.to_ascii_lowercase(), key.to_ascii_lowercase());
    let mut shown = String::new();
    let mut end = 0;
    for (start, found) in searched.match_indices(&key) {
        shown.push_str(&message[end..start]);
        shown.push_str("[key]");
        end = start + found.len();
    }
    shown + &message[end..]
}

pub(crate) fn client_error(error: reqwest::Error) -> Error {
    let cause = std::error::Error::source(&error).map_or_else(String::new, |c| format!(": {c}"));
    Error::Config(format!("cannot build the HTTP client: {error}{cause}"))
}

impl LlmClient {
    pub fn new(configs: Vec<ProviderConfig>) -> Result<Self> {
        let providers = configs
            .into_iter()
            .map(|config| {
                let local = config.is_local();
                Provider::new(config, local, None)
            })
            .collect::<Result<_>>()?;
        Ok(Self::of(providers))
    }

    pub fn judge(config: ProviderConfig) -> Result<Self> {
        Self::judge_with(config, system_lookup)
    }

    fn judge_with(config: ProviderConfig, lookup: Lookup) -> Result<Self> {
        let local = is_local_url(&config.base_url);
        Provider::new(config, local, Some(lookup)).map(|p| Self::of(vec![p]))
    }

    fn of(providers: Vec<Provider>) -> Self {
        Self {
            providers: providers.into_iter().map(Arc::new).collect(),
            connections: RwLock::default(),
            cache: GenerationCache::new(512),
            retries: 3,
            no_llm: false,
            meter: None,
        }
    }

    pub fn with_meter(self, meter: Arc<dyn Meter>) -> Self {
        Self {
            meter: Some(meter),
            ..self
        }
    }

    fn tally(
        &self,
        p: &Provider,
        model: &str,
        request: &ChatRequest,
        body: &serde_json::Value,
    ) -> Result<Option<Tally>> {
        let Some(meter) = &self.meter else {
            return Ok(None);
        };
        let call = Call {
            connection: p.connection.then(|| p.id.clone()),
            provider: p.config.kind,
            name: p.config.name.clone(),
            model: model.into(),
            local: p.reads_here(Some(model)),
        };
        let tools = body.get("tools").map_or(0, |tools| tools.to_string().len());
        let input = input_estimate(request, tools);
        Tally::start(meter.clone(), call, input, request.max_tokens).map(Some)
    }

    pub fn without_generation(self) -> Self {
        Self {
            no_llm: true,
            ..self
        }
    }

    pub async fn judge_may_read(&self, policy: LlmPolicy) -> Result<()> {
        if self.no_llm || policy == LlmPolicy::NoLlm {
            return Err(Error::Policy(
                "the policy is no_llm (the collection's, or LUMEN_NO_LLM), so no LLM may read this text"
                    .into(),
            ));
        }
        for provider in &self.providers {
            provider.route(policy, &provider.config.model).await?;
        }
        Ok(())
    }

    pub fn generation_allowed(&self, policy: LlmPolicy) -> bool {
        !self.no_llm && policy != LlmPolicy::NoLlm
    }

    fn all(&self) -> Vec<Arc<Provider>> {
        let connections = self
            .connections
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        connections.iter().chain(&self.providers).cloned().collect()
    }

    fn named(&self, name: &str) -> Vec<Arc<Provider>> {
        let mut all = self.all();
        all.retain(|p| p.answers_to(name));
        all
    }

    pub async fn require_connected(&self, name: &str) -> Result<()> {
        if name != "default" && self.named(name).is_empty() {
            return Err(unknown_provider(name));
        }
        let mut usable = self.all();
        usable.retain(|p| p.answers_to(name) || !p.config.named_only);
        if usable.iter().any(|p| p.connected_unprobed()) {
            return Ok(());
        }
        let mut probes: FuturesUnordered<_> = usable
            .iter()
            .filter(|p| p.needs_probe())
            .map(|p| listening(&p.config.base_url))
            .collect();
        while let Some(answered) = probes.next().await {
            if answered {
                return Ok(());
            }
        }
        Err(Error::NoModel)
    }

    pub fn statuses(&self) -> Vec<ProviderStatus> {
        self.all()
            .iter()
            .map(|p| ProviderStatus {
                id: p.id.clone(),
                connection: p.connection,
                name: p.config.name.clone(),
                base_url: p.config.base_url.clone(),
                model: p.config.model.clone(),
                local: p.reads_here(None),
                named_only: p.config.named_only,
                has_key: p.api_key.is_some(),
                available: !p.lacks_key(),
                breaker: p.breaker.state(),
            })
            .collect()
    }

    pub fn has_connection(&self, id: &str) -> bool {
        self.all().iter().any(|p| p.connection && p.id == id)
    }

    pub fn cache_stats(&self) -> (u64, u64) {
        (
            self.cache.hits.load(Ordering::Relaxed),
            self.cache.misses.load(Ordering::Relaxed),
        )
    }

    fn candidates(
        &self,
        name: &str,
        policy: LlmPolicy,
        model: Option<&str>,
    ) -> Result<Vec<Arc<Provider>>> {
        self.permitted(self.named(name), name, policy, model)
    }

    fn permitted(
        &self,
        mut candidates: Vec<Arc<Provider>>,
        name: &str,
        policy: LlmPolicy,
        model: Option<&str>,
    ) -> Result<Vec<Arc<Provider>>> {
        if self.no_llm {
            return Err(Error::Policy(
                "LUMEN_NO_LLM is set, so no LLM may read document text".into(),
            ));
        }
        if policy == LlmPolicy::NoLlm {
            return Err(Error::Policy(
                "collection policy is no_llm, so no LLM may read its text".into(),
            ));
        }
        if candidates.is_empty() {
            return Err(match name {
                "default" => Error::NoModel,
                _ => unknown_provider(name),
            });
        }
        candidates.retain(|p| {
            policy == LlmPolicy::RemoteAllowed || p.judge.is_some() || p.reads_here(model)
        });
        if candidates.is_empty() {
            return Err(Error::Policy(format!(
                "collection policy is {} and provider '{name}' is remote",
                policy.as_str()
            )));
        }
        candidates.retain(|p| !p.lacks_key());
        if candidates.is_empty() {
            return Err(Error::Upstream(format!("provider '{name}' has no key")));
        }
        Ok(candidates)
    }

    async fn choose(
        &self,
        name: &str,
        policy: LlmPolicy,
        model: Option<&str>,
    ) -> Result<Arc<Provider>> {
        let mut candidates = self.candidates(name, policy, model)?;
        let last = candidates.pop().ok_or(Error::NoModel)?;
        for p in candidates {
            if p.is_there().await {
                return Ok(p);
            }
        }
        Ok(last)
    }

    pub async fn offers(&self, policy: LlmPolicy) -> Vec<ModelOffer> {
        let mut usable = self.candidates("default", policy, None).unwrap_or_default();
        usable.retain(|p| p.breaker.state() != BreakerState::Open);
        let there = usable.iter().map(async |p| {
            (p.connected_unprobed() || listening(&p.config.base_url).await).then(|| p.offer())
        });
        futures::future::join_all(there)
            .await
            .into_iter()
            .flatten()
            .collect()
    }

    pub async fn next_after(&self, failed: &str, policy: LlmPolicy) -> Option<ModelOffer> {
        let failed = self.choose(failed, policy, None).await.ok()?;
        self.offer_except(&failed.id, policy).await
    }

    pub async fn next_after_served(
        &self,
        failed: &Served,
        policy: LlmPolicy,
    ) -> Option<ModelOffer> {
        self.offer_except(&failed.id, policy).await
    }

    async fn offer_except(&self, id: &str, policy: LlmPolicy) -> Option<ModelOffer> {
        let offers = self.offers(policy).await;
        offers.into_iter().find(|offer| offer.provider != id)
    }

    async fn open(
        &self,
        p: &Provider,
        http: &reqwest::Client,
        model: &str,
        request: &ChatRequest,
        mut body: serde_json::Value,
    ) -> Result<(LineStream, Option<Tally>)> {
        if !p.breaker.allow() {
            return Err(Error::Upstream(format!(
                "{}: The model failed several times in a row, so Lumen waits a moment before it asks again.",
                p.config.name
            )));
        }
        let permit = p.permits.clone().acquire_owned().await.map_err(up)?;
        let url = p.config.kind.url(&p.config, model);
        if p.refuses_stream_options.load(Ordering::Relaxed) {
            drop_stream_options(&mut body);
        }
        let tally = self.tally(p, model, request, &body)?;
        match self.send_with_retry(p, http, &url, &mut body).await {
            Ok(response) => {
                p.breaker.success();
                p.has_answered.store(true, Ordering::Relaxed);
                Ok((lines(response.bytes_stream(), LARGEST_REPLY, permit), tally))
            }
            Err(Unanswered { error, unread }) => {
                if let Some(tally) = tally.filter(|_| unread) {
                    tally.refused();
                }
                p.breaker.failure();
                tracing::warn!(provider = %p.config.name, %error, "provider failed");
                Err(error)
            }
        }
    }

    pub async fn stream(
        &self,
        provider: &str,
        policy: LlmPolicy,
        request: ChatRequest,
    ) -> Result<Generation> {
        let p = self
            .choose(provider, policy, request.model.as_deref())
            .await?;
        let model = request.model.as_ref().unwrap_or(&p.config.model);
        self.generate(&p, model, policy, &request).await
    }

    async fn generate(
        &self,
        p: &Provider,
        model: &str,
        policy: LlmPolicy,
        request: &ChatRequest,
    ) -> Result<Generation> {
        let http = p.route(policy, model).await?;
        Ok(Generation {
            tokens: self.stream_from(p, http, model, request).await?,
            served: Served::by(p, model),
        })
    }

    async fn stream_from(
        &self,
        p: &Provider,
        http: &reqwest::Client,
        model: &str,
        request: &ChatRequest,
    ) -> Result<TokenStream> {
        let key = cache_key(&p.id, model, request);
        if let Some(text) = self.cache.get(&key) {
            return Ok(futures::stream::iter(chunk_words(&text).into_iter().map(Ok)).boxed());
        }
        let kind = p.config.kind;
        let (mut lines, mut tally) = self
            .open(
                p,
                http,
                model,
                request,
                p.config.fitted(kind.body(model, request)),
            )
            .await?;
        let name = p.config.name.clone();
        let judge = p.judge.is_some();
        let key = p.api_key.clone();
        let stream = async_stream::try_stream! {
            let mut ended = false;
            let mut counts_may_follow = false;
            while let Some(line) = lines.next().await {
                let line = line?;
                if let Some(tally) = tally.as_mut() {
                    count_line(kind, &line, &mut tally.usage);
                }
                if carries_call(kind, &line) {
                    Err(Error::Upstream(format!("{name}: the reply was a tool call, not text")))?;
                }
                let parsed = kind.parse(&line);
                if let Some(tally) = tally.as_mut()
                    && let StreamLine::Delta(text) | StreamLine::Finish(text) = &parsed
                {
                    tally.received += text.len();
                }
                match parsed {
                    StreamLine::Delta(text) => yield text,
                    StreamLine::Finish(text) => {
                        yield text;
                        ended = true;
                        counts_may_follow = matches!(kind, ProviderKind::Openai | ProviderKind::Azure);
                        break;
                    }
                    StreamLine::Done => {
                        ended = true;
                        break;
                    }
                    StreamLine::Fail(_) if judge => Err(Error::Upstream(format!("{name}: the reply ended with an error or was cut")))?,
                    StreamLine::Fail(message) => Err(Error::Upstream(format!("{name}: {}", hide_key(&message, key.as_ref().map(|k| k.as_str())))))?,
                    StreamLine::Skip => {}
                }
            }
            if !ended {
                Err(Error::Upstream(format!("{name}: stream ended before completion")))?;
            }
            if let Some(tally) = tally.as_mut() {
                tally.ended = true;
            }
            if let Some(tally) = tally.as_mut().filter(|_| counts_may_follow) {
                let rest = async {
                    while let Some(Ok(line)) = lines.next().await {
                        count_line(kind, &line, &mut tally.usage);
                        if kind.parse(&line) == StreamLine::Done {
                            break;
                        }
                    }
                };
                let _ = tokio::time::timeout(COUNTS_WAIT, rest).await;
            }
        };
        Ok(stream.boxed())
    }

    pub fn remember(&self, served: &Served, request: &ChatRequest, text: &str) {
        self.cache.put(
            cache_key(&served.id, &served.model, request),
            text.to_string(),
        );
    }

    pub async fn complete(
        &self,
        provider: &str,
        policy: LlmPolicy,
        request: ChatRequest,
    ) -> Result<String> {
        let generation = self.stream(provider, policy, request.clone()).await?;
        self.read_all(generation, &request).await
    }

    pub async fn complete_again(
        &self,
        served: &Served,
        policy: LlmPolicy,
        request: ChatRequest,
    ) -> Result<String> {
        let mut same = self.all();
        same.retain(|p| p.id == served.id && p.connection == served.connection);
        let permitted = self.permitted(same, &served.name, policy, Some(&served.model))?;
        let p = permitted.first().ok_or(Error::NoModel)?;
        let generation = self.generate(p, &served.model, policy, &request).await?;
        self.read_all(generation, &request).await
    }

    async fn read_all(&self, mut generation: Generation, request: &ChatRequest) -> Result<String> {
        let mut out = String::new();
        while let Some(piece) = generation.tokens.next().await {
            out.push_str(&piece?);
        }
        self.remember(&generation.served, request, &out);
        Ok(out)
    }

    async fn send_with_retry(
        &self,
        p: &Provider,
        http: &reqwest::Client,
        url: &str,
        body: &mut serde_json::Value,
    ) -> std::result::Result<reqwest::Response, Unanswered> {
        let mut attempt = 0;
        loop {
            let outcome = p
                .config
                .kind
                .authorize(
                    http.post(url).json(&*body),
                    p.api_key.as_ref().map(|k| k.as_str()),
                )
                .send()
                .await;
            let outcome = match outcome {
                Ok(r) if r.status().is_success() => return Ok(r),
                Ok(r)
                    if matches!(r.status().as_u16(), 400 | 422)
                        && body.get("stream_options").is_some() =>
                {
                    let status = r.status();
                    let told = read_body(r).await.unwrap_or_default();
                    if !String::from_utf8_lossy(&told).contains("stream_options") {
                        return Err(Unanswered {
                            error: p.turned_down(status, &told),
                            unread: true,
                        });
                    }
                    p.refuses_stream_options.store(true, Ordering::Relaxed);
                    drop_stream_options(body);
                    continue;
                }
                other => other,
            };
            let unread = match &outcome {
                Ok(r) => r.status().is_client_error(),
                Err(e) => e.is_connect(),
            };
            let retry_after = match &outcome {
                Ok(r) if r.status().as_u16() == 429 || r.status().is_server_error() => r
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .map(Duration::from_secs),
                Ok(_) => {
                    return Err(Unanswered {
                        error: p.explain(outcome, url).await,
                        unread,
                    });
                }
                Err(e) if (e.is_timeout() || e.is_connect()) && !(e.is_connect() && p.local) => {
                    None
                }
                Err(_) => {
                    return Err(Unanswered {
                        error: p.explain(outcome, url).await,
                        unread,
                    });
                }
            };
            attempt += 1;
            if attempt > self.retries {
                return Err(Unanswered {
                    error: p.explain(outcome, url).await,
                    unread,
                });
            }
            let backoff = Duration::from_millis(200 * 2u64.pow(attempt))
                + Duration::from_millis(fastrand::u64(0..250));
            tokio::time::sleep(retry_after.unwrap_or(backoff).min(Duration::from_secs(20))).await;
        }
    }
}

struct Unanswered {
    error: Error,
    unread: bool,
}

fn drop_stream_options(body: &mut serde_json::Value) {
    if let Some(body) = body.as_object_mut() {
        body.remove("stream_options");
    }
}

fn cache_key(provider: &str, model: &str, request: &ChatRequest) -> String {
    let mut h = Sha256::new();
    h.update(provider);
    h.update(model);
    h.update(request.max_tokens.to_le_bytes());
    h.update(request.temperature.to_le_bytes());
    for m in &request.messages {
        h.update(&m.role);
        h.update([0]);
        match &m.content {
            Content::Text(text) => h.update(text),
            Content::Parts(parts) => {
                h.update([0xff]);
                h.update(serde_json::json!(parts).to_string());
            }
        }
        h.update([0]);
    }
    hex::encode(h.finalize())
}

fn chunk_words(text: &str) -> Vec<String> {
    text.split_inclusive(' ').map(String::from).collect()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const FAST: Duration = Duration::from_secs(20);

    fn sent(
        chunk: &'static [u8],
    ) -> impl Stream<Item = std::result::Result<Bytes, std::io::Error>> {
        futures::stream::repeat_with(move || Ok(Bytes::from_static(chunk)))
    }

    #[tokio::test]
    async fn a_long_line_in_many_pieces_is_read_once() {
        let pieces = 1 << 17;
        let mut lines = lines(sent(&[b'x'; 64]).take(pieces), LARGEST_REPLY, ());
        let line = tokio::time::timeout(FAST, lines.next()).await.unwrap();
        assert_eq!(line.unwrap().unwrap().len(), pieces * 64);
        assert!(lines.next().await.is_none());
    }

    #[tokio::test]
    async fn lines_are_split_wherever_the_pieces_end() {
        let pieces = ["a", "b\n\nc", "\n", "d"];
        let bytes = futures::stream::iter(pieces.map(|p| Ok::<_, std::io::Error>(p.into())));
        let read: Vec<_> = lines(bytes, LARGEST_REPLY, ())
            .map(|line| line.unwrap())
            .collect()
            .await;
        assert_eq!(read, ["ab\n", "\n", "c\n", "d"]);
    }

    #[tokio::test]
    async fn a_reply_without_a_line_break_gives_way_to_a_time_limit() {
        let mut endless = lines(sent(b""), LARGEST_REPLY, ());
        let waited = tokio::time::timeout(Duration::from_millis(100), endless.next()).await;
        assert!(waited.is_err());
    }

    #[tokio::test]
    async fn a_reply_over_the_size_limit_is_an_error() {
        for chunk in [b"xxxxxxxx", b"xxxxxxx\n"] {
            let read: Vec<_> = lines(sent(chunk).take(1000), 100, ()).collect().await;
            let error = read.last().unwrap().as_ref().unwrap_err();
            assert!(error.to_string().contains(REPLY_TOO_LARGE), "{error}");
            assert!(read.len() < 14);
        }
    }

    #[test]
    fn a_key_with_spaces_around_it_is_hidden_too() {
        for key in ["Marked-Key ", " Marked-Key\n"] {
            assert_eq!(hide_key("bad key marked-key", Some(key)), "bad key [key]");
        }
        assert_eq!(hide_key("a b", Some(" ")), "a b");
    }
    use crate::content::Part;
    use serde_json::json;

    pub(super) fn provider(name: &str, url: &str, key_env: Option<&str>) -> ProviderConfig {
        ProviderConfig {
            name: name.into(),
            base_url: url.into(),
            model: "m".into(),
            api_key_env: key_env.map(String::from),
            local: None,
            max_concurrency: 1,
            timeout_secs: 5,
            kind: ProviderKind::Openai,
            api_version: None,
            named_only: false,
            openai_effort: BTreeMap::new(),
            openai_address: None,
        }
    }

    fn pick(client: &LlmClient, name: &str, policy: LlmPolicy) -> Result<Arc<Provider>> {
        client.candidates(name, policy, None).map(|c| c[0].clone())
    }

    #[test]
    fn local_only_blocks_remote_providers() {
        let client =
            LlmClient::new(vec![provider("hosted", "https://api.example.com/v1", None)]).unwrap();
        for policy in [LlmPolicy::LocalOnly, LlmPolicy::AskEachTime] {
            assert!(matches!(
                pick(&client, "default", policy),
                Err(Error::Policy(_))
            ));
        }
        assert!(pick(&client, "default", LlmPolicy::RemoteAllowed).is_ok());
    }

    #[test]
    fn local_providers_serve_local_only_collections() {
        let client = LlmClient::new(vec![
            provider("hosted", "https://api.example.com/v1", None),
            provider("mock", "http://127.0.0.1:7701/v1", None),
        ])
        .unwrap();
        assert_eq!(
            pick(&client, "default", LlmPolicy::LocalOnly)
                .unwrap()
                .config
                .name,
            "mock"
        );
    }

    #[tokio::test]
    async fn a_named_only_provider_is_used_only_when_it_is_named() {
        let (url, _) = recording_listener().await;
        let mut stand_in = provider("stand-in", &url, None);
        stand_in.named_only = true;
        let client = LlmClient::new(vec![stand_in]).unwrap();
        assert!(matches!(
            client.require_connected("default").await,
            Err(Error::NoModel)
        ));
        assert!(matches!(
            pick(&client, "default", LlmPolicy::LocalOnly),
            Err(Error::NoModel)
        ));
        assert!(client.require_connected("stand-in").await.is_ok());
        assert!(pick(&client, "stand-in", LlmPolicy::LocalOnly).is_ok());
        assert!(client.statuses()[0].named_only);
    }

    #[tokio::test]
    async fn a_provider_without_its_key_or_server_is_not_connected() {
        let keyed = provider(
            "hosted",
            "https://api.example.com/v1",
            Some("LUMEN_TEST_UNSET_KEY"),
        );
        let (_held, closed) = closed_port();
        let stopped = provider("local", &closed, None);
        let client = LlmClient::new(vec![keyed, stopped]).unwrap();
        for name in ["default", "hosted", "local"] {
            assert!(matches!(
                client.require_connected(name).await,
                Err(Error::NoModel)
            ));
        }
    }

    #[tokio::test]
    async fn a_local_server_that_accepts_but_never_answers_is_connected() {
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", silent.local_addr().unwrap());
        let client = LlmClient::new(vec![provider("slow", &url, None)]).unwrap();
        assert!(client.require_connected("default").await.is_ok());
    }

    #[tokio::test]
    async fn a_keyed_provider_is_connected_without_probing_a_local_one() {
        let (url, seen) = recording_listener().await;
        let local = provider("local", &url, None);
        let keyed = provider(
            "hosted",
            "https://api.example.com/v1",
            Some("CARGO_MANIFEST_DIR"),
        );
        let client = LlmClient::new(vec![local, keyed]).unwrap();
        for name in ["default", "local"] {
            assert!(client.require_connected(name).await.is_ok());
        }
        tokio::task::yield_now().await;
        assert_eq!(seen.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn an_unknown_name_is_reported_with_or_without_a_model() {
        let (_held, closed) = closed_port();
        for url in [closed, one_reply_server("hello").await] {
            let client = LlmClient::new(vec![provider("local", &url, None)]).unwrap();
            assert!(matches!(
                client.require_connected("typo").await,
                Err(Error::Config(message)) if message.contains("typo")
            ));
        }
    }

    pub(super) async fn recording_listener() -> (String, Arc<std::sync::atomic::AtomicUsize>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = seen.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                counter.fetch_add(1, Ordering::SeqCst);
                drop(socket);
            }
        });
        (url, seen)
    }

    fn ask() -> ChatRequest {
        ChatRequest {
            messages: vec![Message::user("secret passage")],
            model: None,
            max_tokens: 8,
            temperature: 0.0,
        }
    }

    #[tokio::test]
    async fn no_llm_collections_reach_no_provider_even_a_local_one() {
        let (url, seen) = recording_listener().await;
        let client = LlmClient::new(vec![provider("local", &url, None)]).unwrap();
        for name in ["default", "local"] {
            let refused = client.stream(name, LlmPolicy::NoLlm, ask()).await;
            assert!(matches!(refused, Err(Error::Policy(_))));
        }
        assert!(matches!(
            client.complete("local", LlmPolicy::NoLlm, ask()).await,
            Err(Error::Policy(_))
        ));
        assert!(!client.generation_allowed(LlmPolicy::NoLlm));
        assert_eq!(seen.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_client_without_generation_refuses_every_policy() {
        let (url, seen) = recording_listener().await;
        let client = LlmClient::new(vec![provider("local", &url, None)])
            .unwrap()
            .without_generation();
        for policy in [
            LlmPolicy::LocalOnly,
            LlmPolicy::RemoteAllowed,
            LlmPolicy::NoLlm,
        ] {
            assert!(!client.generation_allowed(policy));
            let refused = client.stream("default", policy, ask()).await;
            assert!(matches!(refused, Err(Error::Policy(_))));
        }
        assert_eq!(seen.load(Ordering::SeqCst), 0);
        let open = LlmClient::new(vec![provider("local", &url, None)]).unwrap();
        assert!(
            open.stream("local", LlmPolicy::LocalOnly, ask())
                .await
                .is_err()
        );
        assert!(seen.load(Ordering::SeqCst) > 0);
    }

    #[test]
    fn providers_without_keys_are_unavailable() {
        let client = LlmClient::new(vec![provider(
            "hosted",
            "https://api.example.com/v1",
            Some("LUMEN_TEST_MISSING_KEY"),
        )])
        .unwrap();
        assert!(matches!(
            pick(&client, "hosted", LlmPolicy::RemoteAllowed),
            Err(Error::Upstream(_))
        ));
        assert!(!client.statuses()[0].available);
    }

    async fn one_reply_server(text: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let body = format!(
            "data: {}

data: [DONE]

",
            json!({"choices": [{"delta": {"content": text}}]})
        );
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request).await;
            let head = format!(
                "HTTP/1.1 200 OK
content-type: text/event-stream
content-length: {}
connection: close

",
                body.len()
            );
            socket.write_all(head.as_bytes()).await.unwrap();
            socket.write_all(body.as_bytes()).await.unwrap();
        });
        format!("http://{address}/v1")
    }

    async fn split_reply_server(body: Vec<u8>, at: usize) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request).await;
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            socket.write_all(head.as_bytes()).await.unwrap();
            socket.write_all(&body[..at]).await.unwrap();
            socket.flush().await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            socket.write_all(&body[at..]).await.unwrap();
        });
        format!("http://{address}/v1")
    }

    #[tokio::test]
    async fn a_character_split_across_two_packets_arrives_whole() {
        let body = format!(
            "data: {}\n\ndata: [DONE]\n\n",
            json!({"choices": [{"delta": {"content": "café €5"}}]})
        )
        .into_bytes();
        let at = body.iter().position(|&b| b == 0xC3).unwrap() + 1;
        let url = split_reply_server(body, at).await;
        let client = LlmClient::new(vec![provider("split", &url, None)]).unwrap();
        let request = ChatRequest {
            messages: vec![],
            model: None,
            max_tokens: 8,
            temperature: 0.0,
        };
        let text = client
            .complete("default", LlmPolicy::LocalOnly, request)
            .await
            .unwrap();
        assert_eq!(text, "café €5");
    }

    fn closed_port() -> (tokio::net::TcpSocket, String) {
        let held = tokio::net::TcpSocket::new_v4().unwrap();
        held.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let url = format!("http://{}/v1", held.local_addr().unwrap());
        (held, url)
    }

    #[tokio::test]
    async fn default_falls_over_to_the_next_provider() {
        let (_held, closed) = closed_port();
        let client = LlmClient::new(vec![
            provider("down", &closed, None),
            provider("up", &one_reply_server("hello").await, None),
        ])
        .unwrap();
        let request = ChatRequest {
            messages: vec![],
            model: None,
            max_tokens: 8,
            temperature: 0.0,
        };
        let mut generation = client
            .stream("default", LlmPolicy::LocalOnly, request)
            .await
            .unwrap();
        assert_eq!(generation.served.label(), "up/m");
        assert_eq!(generation.tokens.next().await.unwrap().unwrap(), "hello");
    }

    struct Exchange {
        head: String,
        body: serde_json::Value,
        reply: Result<String>,
    }

    pub(super) async fn capturing_server(
        stream: &str,
    ) -> (String, tokio::task::JoinHandle<(String, String)>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let stream = stream.to_string();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut seen = Vec::new();
            let mut buffer = [0u8; 4096];
            let (head, body) = loop {
                let n = socket.read(&mut buffer).await.unwrap();
                assert!(n > 0, "client closed before sending the request");
                seen.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&seen).into_owned();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let length = head
                        .lines()
                        .find_map(|l| {
                            l.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if body.len() >= length {
                        break (head.to_string(), body.to_string());
                    }
                }
            };
            let reply = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{stream}",
                stream.len()
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
            (head, body)
        });
        (format!("http://{address}"), server)
    }

    pub(super) async fn streaming_server() -> (String, tokio::sync::oneshot::Sender<()>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (more, wanted) = tokio::sync::oneshot::channel();
        let piece = |text| {
            format!(
                "data: {}\n\n",
                json!({"choices": [{"delta": {"content": text}}]})
            )
        };
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0; 4096]).await;
            let head = "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n";
            let first = format!("{head}{}", piece("first "));
            socket.write_all(first.as_bytes()).await.unwrap();
            wanted.await.unwrap();
            let last = format!("{}data: [DONE]\n\n", piece("second"));
            socket.write_all(last.as_bytes()).await.unwrap();
        });
        (url, more)
    }

    async fn exchange(kind: ProviderKind, stream: &str) -> Exchange {
        let (url, server) = capturing_server(stream).await;
        let mut config = provider("p", &url, Some("LUMEN_TEST_UNSET_KEY"));
        config.kind = kind;
        let mut client = LlmClient::new(vec![config]).unwrap();
        Arc::get_mut(&mut client.providers[0]).unwrap().api_key =
            Some(Zeroizing::new("secret-key".into()));
        let request = ChatRequest {
            messages: vec![Message::system("cite"), Message::user("q")],
            model: None,
            max_tokens: 16,
            temperature: 0.0,
        };
        let reply = client.complete("p", LlmPolicy::LocalOnly, request).await;
        let (head, body) = server.await.unwrap();
        Exchange {
            head: head.to_lowercase(),
            body: serde_json::from_str(&body).unwrap(),
            reply,
        }
    }

    #[tokio::test]
    async fn anthropic_speaks_the_messages_api() {
        let stream = concat!(
            "event: message_start\n",
            "data: {\"type\":\"message_start\",\"message\":{\"id\":\"m\"}}\n\n",
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello \"}}\n\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"there\"}}\n\n",
            "event: message_stop\n",
            "data: {\"type\":\"message_stop\"}\n\n",
        );
        let x = exchange(ProviderKind::Anthropic, stream).await;
        assert!(x.head.starts_with("post /messages http/1.1"));
        assert!(x.head.contains("x-api-key: secret-key"));
        assert!(x.head.contains("anthropic-version: 2026-10-21"));
        assert!(!x.head.contains("authorization:"));
        assert_eq!(x.body["system"], "cite");
        assert_eq!(x.body["messages"][0]["role"], "user");
        assert!(x.body.get("temperature").is_none());
        assert_eq!(x.reply.unwrap(), "Hello there");
    }

    #[tokio::test]
    async fn anthropic_error_events_fail_the_generation() {
        let stream = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\n";
        let x = exchange(ProviderKind::Anthropic, stream).await;
        assert!(matches!(x.reply, Err(Error::Upstream(m)) if m.contains("Overloaded")));
    }

    #[tokio::test]
    async fn gemini_speaks_stream_generate_content() {
        let stream = concat!(
            "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"Hello \"}]}}]}\r\n\r\n",
            "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"there\"}]},\"finishReason\":\"STOP\"}]}\r\n\r\n",
        );
        let x = exchange(ProviderKind::Gemini, stream).await;
        assert!(
            x.head
                .starts_with("post /models/m:streamgeneratecontent?alt=sse http/1.1")
        );
        assert!(x.head.contains("x-goog-api-key: secret-key"));
        assert_eq!(x.body["systemInstruction"]["parts"][0]["text"], "cite");
        assert_eq!(x.body["contents"][0]["parts"][0]["text"], "q");
        assert_eq!(x.reply.unwrap(), "Hello there");
    }

    #[tokio::test]
    async fn ollama_speaks_native_chat() {
        let stream = concat!(
            "{\"message\":{\"role\":\"assistant\",\"content\":\"Hello \"},\"done\":false}\n",
            "{\"message\":{\"role\":\"assistant\",\"content\":\"there\"},\"done\":false}\n",
            "{\"message\":{\"role\":\"assistant\",\"content\":\"\"},\"done\":true}\n",
        );
        let x = exchange(ProviderKind::Ollama, stream).await;
        assert!(x.head.starts_with("post /api/chat http/1.1"));
        assert_eq!(x.body["options"]["num_predict"], 16);
        assert_eq!(x.body["messages"][0]["role"], "system");
        assert_eq!(x.reply.unwrap(), "Hello there");
    }

    #[tokio::test]
    async fn azure_speaks_deployment_chat_completions() {
        let stream = concat!(
            "data: {\"choices\":[]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hello \"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"there\"}}]}\n\n",
            "data: [DONE]\n\n",
        );
        let x = exchange(ProviderKind::Azure, stream).await;
        assert!(x.head.starts_with(
            "post /openai/deployments/m/chat/completions?api-version=2024-10-21 http/1.1"
        ));
        assert!(x.head.contains("api-key: secret-key"));
        assert!(!x.head.contains("authorization:"));
        assert_eq!(x.reply.unwrap(), "Hello there");
    }

    #[tokio::test]
    async fn openai_keeps_bearer_auth() {
        let stream = "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n";
        let x = exchange(ProviderKind::Openai, stream).await;
        assert!(x.head.starts_with("post /chat/completions http/1.1"));
        assert!(x.head.contains("authorization: bearer secret-key"));
        assert_eq!(x.body["temperature"], 0.0);
        assert_eq!(x.reply.unwrap(), "ok");
    }

    #[tokio::test]
    async fn a_final_line_without_a_newline_still_ends_the_stream() {
        let stream = "{\"message\":{\"content\":\"a\"},\"done\":false}\n{\"message\":{\"content\":\"b\"},\"done\":true}";
        let x = exchange(ProviderKind::Ollama, stream).await;
        assert_eq!(x.reply.unwrap(), "ab");
    }

    #[tokio::test]
    async fn a_body_without_an_end_signal_is_an_error() {
        for (kind, stream) in [
            (
                ProviderKind::Openai,
                "data: {\"choices\":[{\"delta\":{\"content\":\"half\"}}]}\n\n",
            ),
            (
                ProviderKind::Anthropic,
                "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"half\"}}\n\n",
            ),
            (
                ProviderKind::Gemini,
                "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"half\"}]}}]}\n\n",
            ),
            (
                ProviderKind::Ollama,
                "{\"message\":{\"content\":\"half\"},\"done\":false}\n",
            ),
        ] {
            let x = exchange(kind, stream).await;
            assert!(
                matches!(&x.reply, Err(Error::Upstream(m)) if m.contains("stream ended before completion")),
                "{kind:?}: {:?}",
                x.reply
            );
        }
    }

    #[tokio::test]
    async fn a_token_limit_stop_is_an_error() {
        let stream = "data: {\"choices\":[{\"delta\":{\"content\":\"cut\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n";
        let x = exchange(ProviderKind::Openai, stream).await;
        assert!(
            matches!(&x.reply, Err(Error::Upstream(m)) if m.contains("answer cut at the token limit"))
        );
    }

    #[test]
    fn a_text_request_keeps_its_cache_key() {
        let request = ChatRequest {
            messages: vec![
                Message::system("cite"),
                Message::user("q"),
                Message {
                    role: "assistant".into(),
                    content: "a".into(),
                },
            ],
            model: None,
            max_tokens: 64,
            temperature: 0.2,
        };
        assert_eq!(
            cache_key("p", "m", &request),
            "04652f42001b3d83278b259c95c4c7de4904c34a4f31cb9f86b1e63a31f88f44"
        );
    }

    #[test]
    fn requests_with_different_parts_have_different_keys() {
        let key = |content: Content| {
            let message = Message {
                role: "user".into(),
                content,
            };
            let request = ChatRequest {
                messages: vec![message],
                ..ask()
            };
            cache_key("p", "m", &request)
        };
        let parts = |text: &str| Content::Parts(vec![Part::Text { text: text.into() }]);
        assert_ne!(key(parts("a")), key(parts("b")));
        assert_ne!(
            key(parts("a")),
            key(json!([{"type": "text", "text": "a"}]).to_string().into())
        );
    }

    #[test]
    fn detects_local_urls() {
        assert!(is_local_url("http://localhost:11434/v1"));
        assert!(is_local_url("http://127.0.0.1:7701/v1"));
        assert!(!is_local_url("https://api.groq.com/openai/v1"));
    }

    fn moved(
        _: String,
        _: u16,
    ) -> futures::future::BoxFuture<'static, std::io::Result<Vec<std::net::SocketAddr>>> {
        static ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let first = ASKED.fetch_add(1, Ordering::SeqCst) == 0;
        let ip = if first {
            [127, 0, 0, 1]
        } else {
            [192, 0, 2, 7]
        };
        Box::pin(async move { Ok(vec![std::net::SocketAddr::from((ip, 0))]) })
    }

    fn elsewhere(
        _: String,
        _: u16,
    ) -> futures::future::BoxFuture<'static, std::io::Result<Vec<std::net::SocketAddr>>> {
        Box::pin(async { Ok(vec![std::net::SocketAddr::from(([192, 0, 2, 7], 0))]) })
    }

    async fn judged(client: &LlmClient, policy: LlmPolicy) -> Result<String> {
        client.complete("judge", policy, ask()).await
    }

    #[tokio::test]
    async fn a_judge_on_this_machine_serves_local_only_and_no_llm_stops_it() {
        let url = one_reply_server("yes").await;
        let client = LlmClient::judge(provider("judge", &url, None)).unwrap();
        assert!(matches!(
            judged(&client, LlmPolicy::NoLlm).await,
            Err(Error::Policy(_))
        ));
        assert_eq!(judged(&client, LlmPolicy::LocalOnly).await.unwrap(), "yes");
        let (url, seen) = recording_listener().await;
        let client = LlmClient::judge(provider("judge", &url, None))
            .unwrap()
            .without_generation();
        assert!(matches!(
            judged(&client, LlmPolicy::RemoteAllowed).await,
            Err(Error::Policy(_))
        ));
        assert_eq!(seen.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn the_config_cannot_declare_a_judge_local() {
        for url in ["http://192.0.2.7:9/v1", "http://host.docker.internal:9/v1"] {
            let config = ProviderConfig {
                local: Some(true),
                ..provider("judge", url, None)
            };
            let client = LlmClient::judge_with(config, elsewhere).unwrap();
            let refused = judged(&client, LlmPolicy::LocalOnly).await.unwrap_err();
            assert!(matches!(refused, Error::Policy(_)), "{url}: {refused}");
        }
    }

    #[tokio::test]
    async fn a_judge_whose_name_moves_after_the_check_is_not_reached() {
        let client =
            LlmClient::judge_with(provider("judge", "http://judge.test:9/v1", None), moved)
                .unwrap();
        let client = LlmClient {
            retries: 0,
            ..client
        };
        let refused = judged(&client, LlmPolicy::LocalOnly).await.unwrap_err();
        assert!(matches!(refused, Error::Upstream(_)), "{refused}");
    }

    #[tokio::test]
    async fn a_redirect_is_an_error_and_its_target_gets_nothing() {
        let (target, seen) = recording_listener().await;
        let url = raw_reply_server(format!("HTTP/1.1 307 Temporary Redirect\r\nlocation: {target}/chat/completions\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")).await;
        for client in [
            LlmClient::judge(provider("judge", &url, None)).unwrap(),
            LlmClient::new(vec![provider("judge", &url, None)]).unwrap(),
        ] {
            let refused = judged(&client, LlmPolicy::RemoteAllowed).await.unwrap_err();
            assert!(refused.to_string().contains("307"), "{refused}");
        }
        assert_eq!(seen.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn an_error_from_a_judge_never_repeats_what_the_judge_said() {
        let body = format!(
            "data: {}\n\n",
            json!({"error": {"message": "cannot read SECRET TEXT"}})
        );
        let url = raw_reply_server(format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len())).await;
        let client = LlmClient::judge(provider("judge", &url, None)).unwrap();
        let failed = judged(&client, LlmPolicy::LocalOnly)
            .await
            .unwrap_err()
            .to_string();
        assert!(!failed.contains("SECRET"), "{failed}");
    }

    pub(super) async fn raw_reply_server(reply: String) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut head = [0u8; 4096];
                let _ = socket.read(&mut head).await;
                let _ = socket.write_all(reply.as_bytes()).await;
                let _ = socket.shutdown().await;
                while matches!(socket.read(&mut head).await, Ok(n) if n > 0) {}
            }
        });
        format!("http://{address}/v1")
    }
}
