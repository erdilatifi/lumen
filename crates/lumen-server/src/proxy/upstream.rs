use std::net::IpAddr;
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode, header};
use bytes::{Bytes, BytesMut};
use reqwest::{Client, RequestBuilder, Response, Url, redirect};
use serde_json::Value;
use tokio::time::{Instant, timeout_at};

use super::error::ProxyError;

pub const DEFAULT_KEY_ENV: &str = "LUMEN_UPSTREAM_API_KEY";
const CLIENT_KEY_ENV: &str = "OPENAI_API_KEY";
const RELAYED: [&str; 3] = ["content-type", "x-request-id", "retry-after"];
const REDACTED: &str = "[redacted]";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpstreamKind {
    #[default]
    OpenAi,
    Azure,
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
}

pub struct Live {
    pub headers: HeaderMap,
    response: Response,
    deadline: Instant,
    read: usize,
}

pub enum Opened {
    Done(Reply),
    Live(Live),
}

pub struct Upstream {
    url: Url,
    kind: UpstreamKind,
    key: Option<String>,
    client: Client,
    max_bytes: usize,
    timeout: Duration,
}

pub fn key_from_env(
    name: Option<&str>,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<Option<String>, ProxyError> {
    let name = name.unwrap_or(DEFAULT_KEY_ENV);
    if name == CLIENT_KEY_ENV {
        return Err(ProxyError::Startup(format!(
            "--upstream-key-env {CLIENT_KEY_ENV} is refused: on the client side that variable holds the proxy token; use {DEFAULT_KEY_ENV}"
        )));
    }
    Ok(lookup(name)
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty()))
}

pub fn is_loopback(url: &Url) -> bool {
    let host = url
        .host_str()
        .unwrap_or_default()
        .trim_start_matches('[')
        .trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

pub fn filter_headers(upstream: &HeaderMap) -> HeaderMap {
    let mut out = HeaderMap::new();
    for name in RELAYED {
        if let Some(v) = upstream.get(name) {
            out.insert(name, v.clone());
        }
    }
    out
}

impl Upstream {
    pub fn new(
        url: &str,
        kind: UpstreamKind,
        key: Option<String>,
        allow_insecure: bool,
        max_bytes: usize,
        timeout: Duration,
    ) -> Result<Self, ProxyError> {
        let startup = |m: String| ProxyError::Startup(m);
        let url = Url::parse(url).map_err(|e| startup(format!("--upstream '{url}': {e}")))?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(startup(
                "--upstream must not carry credentials; pass the key through LUMEN_UPSTREAM_API_KEY"
                    .into(),
            ));
        }
        match url.scheme() {
            "https" => {}
            "http" if allow_insecure || is_loopback(&url) => {}
            "http" => {
                return Err(startup(
                    "--upstream uses plain http to a non-loopback host; use https or pass --allow-insecure-upstream".into(),
                ));
            }
            other => {
                return Err(startup(format!(
                    "--upstream scheme '{other}' is not http(s)"
                )));
            }
        }
        let client = Client::builder()
            .redirect(redirect::Policy::none())
            .no_proxy()
            .build()
            .map_err(|e| startup(format!("cannot build the upstream client: {e}")))?;
        Ok(Self {
            url,
            kind,
            key,
            client,
            max_bytes,
            timeout,
        })
    }

    pub fn origin(&self) -> String {
        let host = self.url.host_str().unwrap_or_default();
        match self.url.port() {
            Some(port) => format!("{}://{host}:{port}", self.url.scheme()),
            None => format!("{}://{host}", self.url.scheme()),
        }
    }

    pub fn is_local(&self) -> bool {
        is_loopback(&self.url)
    }

    pub fn has_key(&self) -> bool {
        self.key.is_some()
    }

    pub fn key_matches(&self, token: &str) -> bool {
        self.key.as_deref() == Some(token)
    }

    fn joined(&self, path: &str) -> String {
        format!("{}/{path}", self.url.as_str().trim_end_matches('/'))
    }

    fn chat_url(&self) -> String {
        match self.kind {
            UpstreamKind::OpenAi => self.joined("chat/completions"),
            UpstreamKind::Azure => self.url.to_string(),
        }
    }

    pub async fn chat(&self, body: &Value) -> Result<Reply, ProxyError> {
        self.send(self.client.post(self.chat_url()).json(body))
            .await
    }

    pub async fn chat_stream(&self, body: &Value) -> Result<Opened, ProxyError> {
        let deadline = Instant::now() + self.timeout;
        let request = self.client.post(self.chat_url()).json(body);
        let opened = async {
            let response = self.open(request, "text/event-stream").await?;
            if response.status().is_success() {
                Ok(Opened::Live(Live {
                    headers: filter_headers(response.headers()),
                    response,
                    deadline,
                    read: 0,
                }))
            } else {
                self.drain(response).await.map(Opened::Done)
            }
        };
        timeout_at(deadline, opened)
            .await
            .map_err(|_| self.timed_out())?
    }

    pub async fn next_chunk(&self, live: &mut Live) -> Result<Option<Bytes>, ProxyError> {
        let chunk = timeout_at(live.deadline, live.response.chunk())
            .await
            .map_err(|_| self.timed_out())?
            .map_err(|e| self.failed(&e))?;
        if let Some(chunk) = &chunk {
            live.read += chunk.len();
            if live.read > self.max_bytes {
                return Err(ProxyError::UpstreamTooLarge(self.max_bytes));
            }
        }
        Ok(chunk)
    }

    pub async fn models(&self) -> Result<Reply, ProxyError> {
        if self.kind == UpstreamKind::Azure {
            return Err(ProxyError::UnsupportedRoute(
                "GET /v1/models: Azure deployments have no model list".into(),
            ));
        }
        let mut url =
            Url::parse(&self.joined("models")).map_err(|e| ProxyError::Upstream(e.to_string()))?;
        url.set_query(None);
        self.send(self.client.get(url)).await
    }

    async fn send(&self, request: RequestBuilder) -> Result<Reply, ProxyError> {
        let exchange = async {
            let response = self.open(request, "application/json").await?;
            self.drain(response).await
        };
        tokio::time::timeout(self.timeout, exchange)
            .await
            .map_err(|_| self.timed_out())?
    }

    async fn open(&self, request: RequestBuilder, accept: &str) -> Result<Response, ProxyError> {
        let mut request = request.header(header::ACCEPT, accept).header(
            header::USER_AGENT,
            concat!("lumen-proxy/", env!("CARGO_PKG_VERSION")),
        );
        if let Some(key) = &self.key {
            request = match self.kind {
                UpstreamKind::OpenAi => request.bearer_auth(key),
                UpstreamKind::Azure => request.header("api-key", key),
            };
        }
        let response = request.send().await.map_err(|e| self.failed(&e))?;
        if response.status().is_redirection() {
            return Err(ProxyError::UpstreamRedirect);
        }
        Ok(response)
    }

    async fn drain(&self, mut response: Response) -> Result<Reply, ProxyError> {
        let status = response.status();
        let headers = filter_headers(response.headers());
        let mut body = BytesMut::new();
        while let Some(chunk) = response.chunk().await.map_err(|e| self.failed(&e))? {
            if body.len() + chunk.len() > self.max_bytes {
                return Err(ProxyError::UpstreamTooLarge(self.max_bytes));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Reply {
            status,
            headers,
            body: self.scrub(body.freeze()),
        })
    }

    fn timed_out(&self) -> ProxyError {
        ProxyError::UpstreamTimeout(self.timeout.as_secs())
    }

    fn failed(&self, e: &reqwest::Error) -> ProxyError {
        let kind = if e.is_connect() {
            "cannot connect"
        } else if e.is_timeout() {
            "timed out"
        } else {
            "transport error"
        };
        ProxyError::Upstream(format!("{kind} ({})", self.origin()))
    }

    pub fn scrub(&self, body: Bytes) -> Bytes {
        let Some(key) = &self.key else {
            return body;
        };
        let escaped = serde_json::to_string(key).unwrap_or_default();
        let escaped = escaped.trim_matches('"');
        let text = String::from_utf8_lossy(&body);
        if !text.contains(key.as_str()) && !text.contains(escaped) {
            return body;
        }
        Bytes::from(
            text.replace(key.as_str(), REDACTED)
                .replace(escaped, REDACTED),
        )
    }
}
