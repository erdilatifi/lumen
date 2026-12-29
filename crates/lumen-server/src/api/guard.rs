use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

use super::error::ApiError;
use crate::access::{Caller, Proof};
use crate::engine::Engine;
use crate::proxy::gate::same;

pub fn hash_key(key: &str) -> String {
    hex::encode(Sha256::digest(key.as_bytes()))
}

pub fn generate_key() -> String {
    format!(
        "lmn_{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

const SECRET_LENGTHS: std::ops::RangeInclusive<usize> = 32..=256;

pub struct StartSecret([u8; 32]);

impl StartSecret {
    pub fn new(secret: &str) -> Option<Self> {
        let usable =
            SECRET_LENGTHS.contains(&secret.len()) && secret.bytes().all(|b| b.is_ascii_graphic());
        usable.then(|| Self(Sha256::digest(secret.as_bytes()).into()))
    }

    fn matches(&self, token: &str) -> bool {
        same(&self.0, &Sha256::digest(token.as_bytes()))
    }
}

const MAX_BUCKETS: usize = 4096;

pub struct RateLimiter {
    per_minute: f64,
    max_buckets: usize,
    buckets: Mutex<HashMap<String, (f64, Instant)>>,
}

impl RateLimiter {
    pub fn new(per_minute: u32) -> Self {
        Self::bounded(per_minute, MAX_BUCKETS)
    }

    fn bounded(per_minute: u32, max_buckets: usize) -> Self {
        Self {
            per_minute: per_minute.max(1) as f64,
            max_buckets,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn check(&self, key: &str) -> Result<(), u64> {
        let capacity = (self.per_minute / 4.0).max(10.0);
        let rate = self.per_minute / 60.0;
        let mut buckets = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if buckets.len() >= self.max_buckets && !buckets.contains_key(key) {
            buckets.retain(|_, (tokens, last)| {
                *tokens + now.duration_since(*last).as_secs_f64() * rate < capacity
            });
        }
        let (tokens, last) = buckets.entry(key.to_string()).or_insert((capacity, now));
        *tokens = (*tokens + now.duration_since(*last).as_secs_f64() * rate).min(capacity);
        *last = now;
        if *tokens >= 1.0 {
            *tokens -= 1.0;
            Ok(())
        } else {
            Err(((1.0 - *tokens) / rate).ceil() as u64)
        }
    }
}

pub fn admit(engine: &Engine) -> Result<(), ApiError> {
    let in_flight = engine.metrics.in_flight.load(Ordering::Relaxed);
    engine.admission.admit(in_flight).map_err(|retry| {
        engine.metrics.inc("shed_total", "");
        let mut e = ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "the predicted latency exceeds the latency budget",
        );
        e.retry_after = Some(retry);
        e
    })
}

#[derive(Debug, Clone)]
pub struct AuditDetail(pub Vec<String>);

fn audited_path(path: &str, detail: Option<&AuditDetail>) -> String {
    match detail {
        Some(AuditDetail(tools)) if !tools.is_empty() => format!("{path}#{}", tools.join(",")),
        _ => path.to_string(),
    }
}

pub struct GuardState {
    pub engine: Arc<Engine>,
    pub limiter: RateLimiter,
}

fn protected(path: &str) -> bool {
    path.starts_with("/v1/") || path == "/mcp"
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| token.trim().to_string())
}

fn host_name(authority: &str) -> &str {
    match authority.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(rest),
        None => authority
            .rsplit_once(':')
            .map_or(authority, |(name, _)| name),
    }
}

fn is_loopback(authority: &str) -> bool {
    let name = host_name(authority).to_ascii_lowercase();
    name == "localhost"
        || name.ends_with(".localhost")
        || name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn same_origin(origin: &str, host: &str) -> bool {
    origin
        .split_once("://")
        .is_some_and(|(_, authority)| authority.eq_ignore_ascii_case(host))
}

fn browser_refusal(headers: &HeaderMap, uri: &Uri, auth_required: bool) -> Option<&'static str> {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .or_else(|| uri.authority().map(|a| a.as_str()));
    if let Some(origin) = headers.get(header::ORIGIN) {
        let matches = origin
            .to_str()
            .is_ok_and(|o| host.is_some_and(|h| same_origin(o, h)));
        if !matches {
            return Some("cross-origin requests are refused");
        }
    }
    match host {
        Some(h) if !auth_required && !is_loopback(h) => Some(
            "without API keys this server answers only on localhost; set LUMEN_REQUIRE_AUTH=true and create a key with `lumen key create`",
        ),
        _ => None,
    }
}

pub async fn guard(
    State(state): State<Arc<GuardState>>,
    mut request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_string();
    if !protected(&path) {
        return next.run(request).await;
    }
    let engine = &state.engine;
    let secret = engine.start_secret.get();
    let bearer = bearer_token(request.headers());
    let started_by = bearer
        .as_deref()
        .is_some_and(|token| secret.is_some_and(|s| s.matches(token)));
    let key = match bearer.as_ref().filter(|_| !started_by) {
        Some(token) => match engine.store.api_key_by_hash(&hash_key(token)) {
            Ok(Some(k)) => Some(k),
            Ok(None) => {
                return ApiError::new(StatusCode::UNAUTHORIZED, unknown_key()).into_response();
            }
            Err(e) => return ApiError::from(e).into_response(),
        },
        None => None,
    };
    let required = engine.requires_key();
    if let Some(reason) = browser_refusal(request.headers(), request.uri(), required) {
        return ApiError::new(StatusCode::FORBIDDEN, reason).into_response();
    }
    if (required || secret.is_some()) && key.is_none() && !started_by {
        return ApiError::new(
            StatusCode::UNAUTHORIZED,
            "this server requires a bearer API key",
        )
        .into_response();
    }
    let client = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip().to_string())
        .unwrap_or_default();
    let bucket = key
        .as_ref()
        .map(|k| format!("key:{}", k.id))
        .unwrap_or(format!("ip:{client}"));
    if let Err(retry) = state.limiter.check(&bucket) {
        engine.metrics.inc("rate_limited_total", "");
        let mut e = ApiError::new(StatusCode::TOO_MANY_REQUESTS, "rate limit exceeded");
        e.retry_after = Some(retry);
        return e.into_response();
    }
    request
        .extensions_mut()
        .insert(Proof(key.is_some() || started_by));
    request
        .extensions_mut()
        .insert(key.as_ref().map_or(Caller::Owner, |k| Caller::Key {
            id: k.id.clone(),
            groups: k.groups.clone(),
            role: k.role,
        }));
    let method = request.method().clone();
    let actor = key.as_ref().map_or("owner".to_string(), |k| k.id.clone());
    if let Some(k) = key {
        let store = engine.store.clone();
        tokio::task::spawn_blocking(move || store.touch_api_key(&k.id));
    }
    let started = Instant::now();
    let response = next.run(request).await;
    if !matches!(method, Method::GET | Method::HEAD | Method::OPTIONS) {
        let store = engine.store.clone();
        let status = response.status().as_u16();
        let audit_path = audited_path(&path, response.extensions().get());
        let written = tokio::task::spawn_blocking(move || {
            store.record_audit(&actor, method.as_str(), &audit_path, status)
        })
        .await;
        if !matches!(written, Ok(Ok(()))) {
            engine.metrics.inc("audit_write_failures_total", "");
        }
    }
    let route = path.split('/').take(3).collect::<Vec<_>>().join("/");
    engine.metrics.inc(
        "http_requests_total",
        &format!(
            "route=\"{route}\",status=\"{}\"",
            response.status().as_u16()
        ),
    );
    engine.metrics.observe(
        &format!("http{route}"),
        started.elapsed().as_secs_f64() * 1000.0,
    );
    response
}

fn unknown_key() -> String {
    format!(
        "unknown or revoked API key; send Authorization: Bearer <key> with a key from `lumen key create <name>`, list keys with `lumen key list`, see {}#wrong-token",
        lumen_core::TROUBLESHOOTING
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bearer_scheme_is_read_in_any_case() {
        let read = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::AUTHORIZATION, value.parse().unwrap());
            bearer_token(&headers)
        };
        assert_eq!(read("Bearer lmn_a").as_deref(), Some("lmn_a"));
        assert_eq!(read("bearer  lmn_a ").as_deref(), Some("lmn_a"));
        assert_eq!(read("Basic abc"), None);
        assert_eq!(read("Bearer"), None);
    }

    #[test]
    fn bucket_refuses_after_capacity() {
        let l = RateLimiter::new(60);
        for _ in 0..15 {
            assert!(l.check("a").is_ok());
        }
        let retry = l.check("a").unwrap_err();
        assert!(retry >= 1);
        assert!(l.check("b").is_ok());
    }

    #[test]
    fn idle_buckets_are_dropped_and_busy_ones_kept() {
        let l = RateLimiter::bounded(60, 8);
        for _ in 0..15 {
            assert!(l.check("busy").is_ok());
        }
        {
            let mut buckets = l.buckets.lock().unwrap();
            let past = Instant::now() - std::time::Duration::from_secs(120);
            for i in 0..7 {
                buckets.insert(format!("idle{i}"), (5.0, past));
            }
        }
        assert!(l.check("new").is_ok());
        let buckets = l.buckets.lock().unwrap();
        assert_eq!(buckets.len(), 2);
        assert!(buckets.contains_key("busy"));
        drop(buckets);
        assert!(l.check("busy").is_err());
    }

    fn headers(pairs: &[(header::HeaderName, &str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(k, v)| (k.clone(), v.parse().unwrap()))
            .collect()
    }

    #[test]
    fn loopback_names_are_recognised() {
        for host in [
            "localhost:7700",
            "127.0.0.1:7700",
            "[::1]:7700",
            "app.localhost",
            "127.4.5.6",
        ] {
            assert!(is_loopback(host), "{host}");
        }
        for host in [
            "evil.example:7700",
            "192.168.1.5:7700",
            "localhost.evil.example",
            "[fe80::1]:7700",
        ] {
            assert!(!is_loopback(host), "{host}");
        }
    }

    #[test]
    fn browsers_from_other_sites_are_refused() {
        let uri = Uri::from_static("/v1/collections");
        let same = headers(&[
            (header::HOST, "127.0.0.1:7700"),
            (header::ORIGIN, "http://127.0.0.1:7700"),
        ]);
        assert_eq!(browser_refusal(&same, &uri, false), None);
        let cross = headers(&[
            (header::HOST, "127.0.0.1:7700"),
            (header::ORIGIN, "https://evil.example"),
        ]);
        assert!(browser_refusal(&cross, &uri, false).is_some());
        assert!(browser_refusal(&cross, &uri, true).is_some());
        let sandboxed = headers(&[(header::HOST, "127.0.0.1:7700"), (header::ORIGIN, "null")]);
        assert!(browser_refusal(&sandboxed, &uri, false).is_some());
    }

    #[test]
    fn rebound_host_needs_a_key() {
        let uri = Uri::from_static("/v1/collections");
        let rebound = headers(&[(header::HOST, "evil.example:7700")]);
        assert!(browser_refusal(&rebound, &uri, false).is_some());
        assert_eq!(browser_refusal(&rebound, &uri, true), None);
        assert_eq!(browser_refusal(&HeaderMap::new(), &uri, false), None);
    }

    #[test]
    fn a_start_secret_is_long_printable_and_matched_whole() {
        let value = "s".repeat(32);
        let secret = StartSecret::new(&value).unwrap();
        assert!(secret.matches(&value));
        for wrong in [
            "",
            &value[1..],
            &format!("{value}s"),
            &value.to_uppercase(),
            &format!(" {value}"),
        ] {
            assert!(!secret.matches(wrong), "{wrong:?}");
        }
        for unusable in [
            "",
            &"s".repeat(31),
            &"s".repeat(257),
            &format!("{value} {value}"),
            &format!("{value}\n"),
            &"é".repeat(32),
        ] {
            assert!(StartSecret::new(unusable).is_none(), "{unusable:?}");
        }
    }

    #[test]
    fn keys_are_long_and_hash_stable() {
        let k = generate_key();
        assert!(k.starts_with("lmn_") && k.len() == 68);
        assert_eq!(hash_key(&k), hash_key(&k));
        assert_ne!(hash_key(&k), hash_key(&generate_key()));
    }
}
