use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::api::verify::problem;

pub const STATUS_HEADER: &str = "x-lumen-status";
pub const REASON_HEADER: &str = "x-lumen-reason";
pub const TRACE_HEADER: &str = "x-lumen-trace";

#[derive(Debug, thiserror::Error)]
pub enum ProxyError {
    #[error("{0}")]
    Startup(String),
    #[error(transparent)]
    Certificate(#[from] lumen_certify::CertifyError),
    #[error(
        "upstream answered with model {served}; the certificate covers {generator}; pin the deployment with --model or re-issue the certificate, see {docs}#alias-change",
        docs = lumen_core::TROUBLESHOOTING
    )]
    ModelMismatch { served: String, generator: String },
    #[error("host '{0}' is not allowed; pass --allow-host to accept it")]
    HostNotAllowed(String),
    #[error("origin '{0}' is not allowed; pass --allow-origin to accept it")]
    OriginNotAllowed(String),
    #[error(
        "missing or wrong proxy token; send Authorization: Bearer <token> with the value of LUMEN_PROXY_TOKEN or <data dir>/proxy.token, printed by `lumen proxy token`, see {docs}#wrong-token",
        docs = lumen_core::TROUBLESHOOTING
    )]
    Unauthorized,
    #[error("no route for {0}")]
    UnsupportedRoute(String),
    #[error("{path} only accepts {allow}")]
    MethodNotAllowed { path: String, allow: &'static str },
    #[error("request body is larger than {0} bytes")]
    BodyTooLarge(usize),
    #[error("{0}")]
    InvalidRequest(String),
    #[error("model '{0}' is not in --allow-model")]
    ModelNotAllowed(String),
    #[error("unknown collection: {0}")]
    UnknownCollection(String),
    #[error("{0}")]
    CollectionPolicy(String),
    #[error("retrieval failed: {0}")]
    Retrieval(String),
    #[error(
        "this proxy has no knowledge to search; start it with `lumen proxy --collection NAME` to retrieve from a collection"
    )]
    RetrievalOff,
    #[error("{0}")]
    FeedbackTarget(String),
    #[error(
        "capture is off, so there is nothing to attach feedback to; set learning.capture_verify = true"
    )]
    CaptureOff,
    #[error("no evidence found in the request; see `lumen proxy check`")]
    NoEvidence,
    #[error(
        "every admission slot is in use; retry after Retry-After seconds or raise --permits and --queue, see {docs}#memory-pressure",
        docs = lumen_core::TROUBLESHOOTING
    )]
    Busy,
    #[error("the upstream answered with a redirect, which is never followed")]
    UpstreamRedirect,
    #[error(
        "the upstream response is larger than {0} bytes; raise --max-response-bytes, see {docs}#memory-pressure",
        docs = lumen_core::TROUBLESHOOTING
    )]
    UpstreamTooLarge(usize),
    #[error(
        "the upstream did not answer within {0} s; raise --timeout or check the upstream, see {docs}#upstream-unreachable",
        docs = lumen_core::TROUBLESHOOTING
    )]
    UpstreamTimeout(u64),
    #[error(
        "the upstream request failed: {0}; check --upstream and that the upstream server is running, see {docs}#upstream-unreachable",
        docs = lumen_core::TROUBLESHOOTING
    )]
    Upstream(String),
}

impl ProxyError {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Startup(_) => "proxy/startup",
            Self::Certificate(e) => e.kind(),
            Self::ModelMismatch { .. } => "proxy/model-mismatch",
            Self::HostNotAllowed(_) => "proxy/host-not-allowed",
            Self::OriginNotAllowed(_) => "proxy/origin-not-allowed",
            Self::Unauthorized => "proxy/unauthorized",
            Self::UnsupportedRoute(_) | Self::MethodNotAllowed { .. } => "proxy/unsupported-route",
            Self::BodyTooLarge(_) => "proxy/body-too-large",
            Self::InvalidRequest(_) => "proxy/invalid-request",
            Self::ModelNotAllowed(_) => "proxy/model-not-allowed",
            Self::UnknownCollection(_) => "proxy/unknown-collection",
            Self::CollectionPolicy(_) => "proxy/collection-policy",
            Self::Retrieval(_) => "proxy/retrieval-failed",
            Self::RetrievalOff => "proxy/retrieval-off",
            Self::FeedbackTarget(_) => "proxy/unknown-feedback-target",
            Self::CaptureOff => "proxy/capture-off",
            Self::NoEvidence => "proxy/no-evidence",
            Self::Busy => "proxy/busy",
            Self::UpstreamRedirect => "proxy/upstream-redirect",
            Self::UpstreamTooLarge(_) => "proxy/upstream-too-large",
            Self::UpstreamTimeout(_) => "proxy/upstream-timeout",
            Self::Upstream(_) => "proxy/upstream-error",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::Startup(_) | Self::Certificate(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::HostNotAllowed(_) => StatusCode::MISDIRECTED_REQUEST,
            Self::OriginNotAllowed(_) => StatusCode::FORBIDDEN,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::UnsupportedRoute(_) => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed { .. } => StatusCode::METHOD_NOT_ALLOWED,
            Self::BodyTooLarge(_) => StatusCode::PAYLOAD_TOO_LARGE,
            Self::InvalidRequest(_)
            | Self::ModelNotAllowed(_)
            | Self::UnknownCollection(_)
            | Self::RetrievalOff => StatusCode::BAD_REQUEST,
            Self::CollectionPolicy(_) => StatusCode::FORBIDDEN,
            Self::Retrieval(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::FeedbackTarget(_) => StatusCode::NOT_FOUND,
            Self::CaptureOff => StatusCode::CONFLICT,
            Self::NoEvidence => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Busy => StatusCode::SERVICE_UNAVAILABLE,
            Self::UpstreamRedirect
            | Self::UpstreamTooLarge(_)
            | Self::Upstream(_)
            | Self::ModelMismatch { .. } => StatusCode::BAD_GATEWAY,
            Self::UpstreamTimeout(_) => StatusCode::GATEWAY_TIMEOUT,
        }
    }
}

impl IntoResponse for ProxyError {
    fn into_response(self) -> Response {
        let mut api = problem(self.status(), self.kind(), self.to_string());
        if matches!(self, Self::Busy) {
            api.retry_after = Some(1);
        }
        let mut response = api.into_response();
        let headers = response.headers_mut();
        headers.insert(STATUS_HEADER, HeaderValue::from_static("error"));
        if let Self::MethodNotAllowed { allow, .. } = self {
            headers.insert(header::ALLOW, HeaderValue::from_static(allow));
        }
        response
    }
}
