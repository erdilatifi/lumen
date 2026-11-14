use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

use super::error::ApiError;
use crate::engine::Engine;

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

pub struct RateLimiter {
    per_minute: f64,
    buckets: Mutex<HashMap<String, (f64, Instant)>>,
}

impl RateLimiter {
    pub fn new(per_minute: u32) -> Self {
        Self {
            per_minute: per_minute.max(1) as f64,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn check(&self, key: &str) -> Result<(), u64> {
        let capacity = (self.per_minute / 4.0).max(10.0);
        let rate = self.per_minute / 60.0;
        let mut buckets = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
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

pub struct GuardState {
    pub engine: Arc<Engine>,
    pub limiter: RateLimiter,
}

fn protected(path: &str) -> bool {
    path.starts_with("/v1/") || path == "/mcp"
}

pub async fn guard(State(state): State<Arc<GuardState>>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_string();
    if !protected(&path) {
        return next.run(request).await;
    }
    let engine = &state.engine;
    let bearer = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .map(String::from);
    let key = match &bearer {
        Some(token) => match engine.store.api_key_by_hash(&hash_key(token)) {
            Ok(Some(k)) => Some(k),
            Ok(None) => {
                return ApiError::new(StatusCode::UNAUTHORIZED, "unknown or revoked API key")
                    .into_response();
            }
            Err(e) => return ApiError::from(e).into_response(),
        },
        None => None,
    };
    let required = engine.config.require_auth || engine.store.active_key_count().unwrap_or(0) > 0;
    if required && key.is_none() {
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
    if let Some(k) = key {
        let store = engine.store.clone();
        tokio::task::spawn_blocking(move || store.touch_api_key(&k.id));
    }
    let started = Instant::now();
    let response = next.run(request).await;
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn keys_are_long_and_hash_stable() {
        let k = generate_key();
        assert!(k.starts_with("lmn_") && k.len() == 68);
        assert_eq!(hash_key(&k), hash_key(&k));
        assert_ne!(hash_key(&k), hash_key(&generate_key()));
    }
}
