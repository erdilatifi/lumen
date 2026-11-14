use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bytes::Bytes;
use futures::stream::{BoxStream, StreamExt};
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use crate::breaker::{Breaker, BreakerState};
use crate::cache::GenerationCache;
use crate::sse::{SseLine, parse_sse_line};

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub content: String,
}

impl Message {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: content.into(),
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: content.into(),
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
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub local: bool,
    pub has_key: bool,
    pub available: bool,
    pub breaker: BreakerState,
}

struct Provider {
    config: ProviderConfig,
    api_key: Option<String>,
    local: bool,
    breaker: Breaker,
    permits: Arc<Semaphore>,
    http: reqwest::Client,
}

pub type TokenStream = BoxStream<'static, Result<String>>;

pub struct LlmClient {
    providers: Vec<Provider>,
    cache: GenerationCache,
    retries: u32,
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

impl LlmClient {
    pub fn new(configs: Vec<ProviderConfig>) -> Self {
        let providers = configs
            .into_iter()
            .map(|config| {
                let api_key = config
                    .api_key_env
                    .as_deref()
                    .and_then(|v| std::env::var(v).ok())
                    .filter(|k| !k.is_empty());
                let local = config
                    .local
                    .unwrap_or_else(|| is_local_url(&config.base_url));
                Provider {
                    permits: Arc::new(Semaphore::new(config.max_concurrency.max(1))),
                    http: reqwest::Client::builder()
                        .connect_timeout(Duration::from_secs(5))
                        .timeout(Duration::from_secs(config.timeout_secs))
                        .build()
                        .unwrap_or_default(),
                    breaker: Breaker::new(5, Duration::from_secs(30)),
                    api_key,
                    local,
                    config,
                }
            })
            .collect();
        Self {
            providers,
            cache: GenerationCache::new(512),
            retries: 3,
        }
    }

    pub fn statuses(&self) -> Vec<ProviderStatus> {
        self.providers
            .iter()
            .map(|p| ProviderStatus {
                name: p.config.name.clone(),
                base_url: p.config.base_url.clone(),
                model: p.config.model.clone(),
                local: p.local,
                has_key: p.api_key.is_some(),
                available: p.api_key.is_some() || p.config.api_key_env.is_none(),
                breaker: p.breaker.state(),
            })
            .collect()
    }

    pub fn cache_stats(&self) -> (u64, u64) {
        (
            self.cache.hits.load(Ordering::Relaxed),
            self.cache.misses.load(Ordering::Relaxed),
        )
    }

    fn pick(&self, name: &str, policy: LlmPolicy) -> Result<&Provider> {
        let candidates: Vec<&Provider> = if name == "default" {
            self.providers.iter().collect()
        } else {
            self.providers
                .iter()
                .filter(|p| p.config.name == name)
                .collect()
        };
        if candidates.is_empty() {
            return Err(Error::Config(format!("no LLM provider named '{name}'")));
        }
        let usable = |p: &&Provider| {
            (p.api_key.is_some() || p.config.api_key_env.is_none())
                && p.breaker.state() != BreakerState::Open
        };
        let allowed: Vec<&Provider> = candidates
            .iter()
            .copied()
            .filter(|p| p.local || policy == LlmPolicy::RemoteAllowed)
            .collect();
        if allowed.is_empty() {
            return Err(Error::Policy(format!(
                "collection policy is {} and provider '{name}' is remote",
                policy.as_str()
            )));
        }
        allowed.into_iter().find(usable).ok_or_else(|| {
            Error::Upstream(format!(
                "no available provider for '{name}' (missing key or circuit open)"
            ))
        })
    }

    pub fn model_for(&self, name: &str, policy: LlmPolicy) -> Option<String> {
        self.pick(name, policy)
            .ok()
            .map(|p| format!("{}/{}", p.config.name, p.config.model))
    }

    pub async fn stream(
        &self,
        provider: &str,
        policy: LlmPolicy,
        request: ChatRequest,
    ) -> Result<TokenStream> {
        let p = self.pick(provider, policy)?;
        let model = request
            .model
            .clone()
            .unwrap_or_else(|| p.config.model.clone());
        let key = cache_key(&p.config.name, &model, &request);
        if let Some(text) = self.cache.get(&key) {
            return Ok(futures::stream::iter(chunk_words(&text).into_iter().map(Ok)).boxed());
        }
        if !p.breaker.allow() {
            return Err(Error::Upstream(format!(
                "circuit open for provider '{}'",
                p.config.name
            )));
        }
        let permit = p.permits.clone().acquire_owned().await.map_err(up)?;
        let body = json!({
            "model": model,
            "messages": request.messages,
            "max_tokens": request.max_tokens,
            "temperature": request.temperature,
            "stream": true,
        });
        let response = match self.send_with_retry(p, &body).await {
            Ok(r) => {
                p.breaker.success();
                r
            }
            Err(e) => {
                p.breaker.failure();
                return Err(e);
            }
        };
        let bytes = response.bytes_stream();
        let stream = async_stream::try_stream! {
            let _permit = permit;
            let mut buffer = String::new();
            let mut bytes = bytes;
            'outer: while let Some(chunk) = bytes.next().await {
                let chunk: Bytes = chunk.map_err(up)?;
                buffer.push_str(&String::from_utf8_lossy(&chunk));
                while let Some(newline) = buffer.find('\n') {
                    let line: String = buffer.drain(..=newline).collect();
                    match parse_sse_line(&line) {
                        SseLine::Delta(text) => yield text,
                        SseLine::Done => break 'outer,
                        SseLine::Skip => {}
                    }
                }
            }
        };
        Ok(stream.boxed())
    }

    pub fn remember(&self, provider: &str, policy: LlmPolicy, request: &ChatRequest, text: &str) {
        if let Ok(p) = self.pick(provider, policy) {
            let model = request
                .model
                .clone()
                .unwrap_or_else(|| p.config.model.clone());
            self.cache
                .put(cache_key(&p.config.name, &model, request), text.to_string());
        }
    }

    pub async fn complete(
        &self,
        provider: &str,
        policy: LlmPolicy,
        request: ChatRequest,
    ) -> Result<String> {
        let mut stream = self.stream(provider, policy, request.clone()).await?;
        let mut out = String::new();
        while let Some(piece) = stream.next().await {
            out.push_str(&piece?);
        }
        self.remember(provider, policy, &request, &out);
        Ok(out)
    }

    async fn send_with_retry(
        &self,
        p: &Provider,
        body: &serde_json::Value,
    ) -> Result<reqwest::Response> {
        let url = format!(
            "{}/chat/completions",
            p.config.base_url.trim_end_matches('/')
        );
        let mut attempt = 0;
        loop {
            let mut req = p.http.post(&url).json(body);
            if let Some(key) = &p.api_key {
                req = req.bearer_auth(key);
            }
            let outcome = req.send().await;
            let retry_after = match &outcome {
                Ok(r) if r.status().is_success() => return outcome.map_err(up),
                Ok(r) if r.status().as_u16() == 429 || r.status().is_server_error() => r
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .map(Duration::from_secs),
                Ok(r) => {
                    return Err(Error::Upstream(format!(
                        "{}: HTTP {}",
                        p.config.name,
                        r.status()
                    )));
                }
                Err(e) if e.is_connect() || e.is_timeout() => None,
                Err(e) => return Err(up(e)),
            };
            attempt += 1;
            if attempt > self.retries {
                return match outcome {
                    Ok(r) => Err(Error::Upstream(format!(
                        "{}: HTTP {} after retries",
                        p.config.name,
                        r.status()
                    ))),
                    Err(e) => Err(up(e)),
                };
            }
            let backoff = Duration::from_millis(200 * 2u64.pow(attempt))
                + Duration::from_millis(fastrand::u64(0..250));
            tokio::time::sleep(retry_after.unwrap_or(backoff).min(Duration::from_secs(20))).await;
        }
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
        h.update(&m.content);
        h.update([0]);
    }
    hex::encode(h.finalize())
}

fn chunk_words(text: &str) -> Vec<String> {
    text.split_inclusive(' ').map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(name: &str, url: &str, key_env: Option<&str>) -> ProviderConfig {
        ProviderConfig {
            name: name.into(),
            base_url: url.into(),
            model: "m".into(),
            api_key_env: key_env.map(String::from),
            local: None,
            max_concurrency: 1,
            timeout_secs: 5,
        }
    }

    #[test]
    fn local_only_blocks_remote_providers() {
        let client = LlmClient::new(vec![provider("hosted", "https://api.example.com/v1", None)]);
        assert!(matches!(
            client.pick("default", LlmPolicy::LocalOnly),
            Err(Error::Policy(_))
        ));
        assert!(client.pick("default", LlmPolicy::RemoteAllowed).is_ok());
    }

    #[test]
    fn local_providers_serve_local_only_collections() {
        let client = LlmClient::new(vec![
            provider("hosted", "https://api.example.com/v1", None),
            provider("mock", "http://127.0.0.1:7701/v1", None),
        ]);
        assert_eq!(
            client
                .pick("default", LlmPolicy::LocalOnly)
                .unwrap()
                .config
                .name,
            "mock"
        );
    }

    #[test]
    fn providers_without_keys_are_unavailable() {
        let client = LlmClient::new(vec![provider(
            "hosted",
            "https://api.example.com/v1",
            Some("LUMEN_TEST_MISSING_KEY"),
        )]);
        assert!(matches!(
            client.pick("hosted", LlmPolicy::RemoteAllowed),
            Err(Error::Upstream(_))
        ));
        assert!(!client.statuses()[0].available);
    }

    #[test]
    fn detects_local_urls() {
        assert!(is_local_url("http://localhost:11434/v1"));
        assert!(is_local_url("http://127.0.0.1:7701/v1"));
        assert!(!is_local_url("https://api.groq.com/openai/v1"));
    }
}
