use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_certify::{CertifyError, OnAlarm, release_exact};
use lumen_core::Error;
use lumen_core::types::LlmPolicy;
use lumen_verify::check::check_exact;
use lumen_verify::request::parse;
use lumen_verify::{Checker, Escalation, Lazy, Limits, Report, VerifyError};

use super::BODY_LIMIT_BYTES;
use super::error::{ApiError, ApiResult};
use super::guard::admit;
use crate::access::Caller;
use crate::capture::Capture;
use crate::engine::{Engine, way_out};

pub const NEEDS_KEY: &str = "/v1/verify needs an API key: run lumen key create (any active key makes every /v1 route and /mcp require a key), or set LUMEN_VERIFY_OPEN=1 on a trusted single-user machine";

pub(crate) fn problem(
    status: StatusCode,
    kind: &'static str,
    detail: impl Into<String>,
) -> ApiError {
    let mut e = ApiError::new(status, detail);
    e.kind = Some(kind);
    e
}

fn rejected(e: VerifyError) -> ApiError {
    problem(
        StatusCode::from_u16(e.status()).unwrap_or(StatusCode::BAD_REQUEST),
        e.kind(),
        e.to_string(),
    )
}

fn certificate(e: CertifyError) -> ApiError {
    problem(StatusCode::CONFLICT, e.kind(), e.to_string())
}

fn limits(e: &Engine) -> Limits {
    let limits = e.config.verify_limits;
    Limits {
        max_bytes: limits.max_bytes.min(BODY_LIMIT_BYTES),
        ..limits
    }
}

pub fn escalation(e: &Arc<Engine>) -> Escalation {
    let cascade = e.config.pipeline.verify.cascade.clone().unwrap_or_default();
    let engine = e.clone();
    let handle = tokio::runtime::Handle::current();
    let id = cascade.model.clone();
    let load = move || handle.block_on(engine.escalation_verifier(&id, LlmPolicy::RemoteAllowed));
    Escalation {
        verifier: Arc::new(Lazy::new(cascade.model, load)),
        low: cascade.low,
        high: cascade.high,
    }
}

fn body(body: Result<Bytes, BytesRejection>, limits: &Limits) -> ApiResult<Bytes> {
    body.map_err(|r| {
        if r.status() == StatusCode::PAYLOAD_TOO_LARGE {
            rejected(VerifyError::TooLarge(format!(
                "request is larger than {} bytes",
                limits.max_bytes
            )))
        } else {
            rejected(VerifyError::Invalid(r.body_text()))
        }
    })
}

#[utoipa::path(post, path = "/v1/verify", request_body = lumen_verify::Request,
    responses((status = 200, description = "a lumen-verify/0.1 report; options.assurance \"exact\" needs no verifier model", body = Report),
        (status = 400, description = "verify/invalid-request: the body is not a valid lumen-verify/0.1 request", body = super::error::Problem, content_type = "application/problem+json"),
        (status = 401, description = "no API key; /v1/verify needs one unless LUMEN_VERIFY_OPEN=1", body = super::error::Problem, content_type = "application/problem+json"),
        (status = 403, description = "a cross-origin request, or a request to a server without API keys whose Host is not a loopback name", body = super::error::Problem, content_type = "application/problem+json"),
        (status = 409, description = "verify/certificate-stale: the server enforces a certificate and the request asks for another assurance; verify/certificate-refused: the report cannot be bound to the certificate", body = super::error::Problem, content_type = "application/problem+json"),
        (status = 413, description = "verify/too-large: over LUMEN_VERIFY_MAX_BYTES, _PASSAGES or _SENTENCES", body = super::error::Problem, content_type = "application/problem+json"),
        (status = 429, description = "rate limit exceeded; Retry-After gives seconds", body = super::error::Problem, content_type = "application/problem+json"),
        (status = 503, description = "verify/model-unavailable: the configured verifier is not downloaded or cannot load (standard assurance only); verify/does-not-fit: assurance \"high\" needs the cascade backend and it does not fit in free memory, the detail gives need and available MB; verify/backend-unavailable: the cascade backend is not downloaded; verify/backend-failed: the verifier failed on a sentence; verify/busy: two checks are already running, Retry-After gives seconds", body = super::error::Problem, content_type = "application/problem+json")))]
pub async fn verify(
    State(e): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
    raw: Result<Bytes, BytesRejection>,
) -> ApiResult<Json<Report>> {
    if !e.config.verify_open && !matches!(caller, Caller::Key { .. }) {
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, NEEDS_KEY));
    }
    let limits = limits(&e);
    let request = parse(&body(raw, &limits)?, &limits).map_err(rejected)?;
    let certification = e.certification.get();
    if let Some(enforcer) = certification.and_then(|c| c.enforcer.as_ref()) {
        enforcer
            .check_assurance(request.options.assurance.as_deref())
            .map_err(certificate)?;
    }
    let checker = if request.is_exact() {
        None
    } else {
        let id = e.served_verifier(&e.config.pipeline.verify.model).await;
        let (verifier, sha256) = e
            .strict_verifier(&id, LlmPolicy::RemoteAllowed)
            .await
            .map_err(|err| match err {
                Error::Policy(_) => problem(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "verify/backend-failed",
                    format!("verifier '{id}': {err}"),
                ),
                _ => problem(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "verify/model-unavailable",
                    format!("verifier '{id}' is unavailable ({err}); {}", way_out(&id)),
                ),
            })?;
        let mut checker = Checker::new(verifier, sha256);
        checker.glossary = e.config.glossary.clone();
        checker.escalation = Some(escalation(&e));
        Some(checker)
    };
    admit(&e)?;
    let permit = e.verify_permits.clone().try_acquire_owned().map_err(|_| {
        let mut busy = problem(
            StatusCode::SERVICE_UNAVAILABLE,
            "verify/busy",
            "two verify requests are already running",
        );
        busy.retry_after = Some(1);
        busy
    })?;
    let (request, report) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let report = match &checker {
            Some(checker) => checker
                .check(&request, &limits)
                .map(|o| (o.report, o.escalated)),
            None => check_exact(&request, &limits).map(|report| (report, Vec::new())),
        };
        (request, report)
    })
    .await
    .map_err(|err| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?;
    let (mut report, escalated) = report.map_err(rejected)?;
    if let Some(certification) = certification {
        certification
            .record(&request, &report)
            .map_err(|err| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?;
        if let Some(enforcer) = &certification.enforcer {
            let watch = match &certification.monitor {
                Some(monitored) => Some(monitored.watch().map_err(certificate)?),
                None => None,
            };
            let action = enforcer
                .apply(&mut report, watch.as_ref(), lumen_core::now_ms())
                .map_err(certificate)?;
            if action == Some(OnAlarm::Exact) {
                let exact = check_exact(&request, &limits).map_err(rejected)?;
                release_exact(&mut report, &exact);
            }
        }
    }
    if e.config.capture_verify {
        Capture {
            store: e.store.clone(),
            sampling: e.config.sampling,
        }
        .record_as(
            "api",
            Some(caller.principal()),
            &request,
            &report,
            &escalated,
        );
    }
    Ok(Json(report))
}
