use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::api::verify::problem;

pub const STATUS_HEADER: &str = "x-lumen-status";
pub const REASON_HEADER: &str = "x-lumen-reason";

#[derive(Debug, thiserror::Error)]
pub enum ProxyError {
    #[error("{0}")]
    Startup(String),
    #[error(transparent)]
    Certificate(#[from] lumen_certify::CertifyError),
    #[error("upstream answered with model {served}; the certificate covers {generator}")]
    ModelMismatch { served: String, generator: String },
    #[error("host '{0}' is not allowed; pass --allow-host to accept it")]
    HostNotAllowed(String),
    #[error("origin '{0}' is not allowed; pass --allow-origin to accept it")]
    OriginNotAllowed(String),
    #[error("missing or wrong proxy token; send Authorization: Bearer <token>")]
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
    #[error("no evidence found in the request; see `lumen proxy check`")]
    NoEvidence,
    #[error("every admission slot is in use")]
    Busy,
    #[error("the upstream answered with a redirect, which is never followed")]
    UpstreamRedirect,
    #[error("the upstream response is larger than {0} bytes")]
    UpstreamTooLarge(usize),
    #[error("the upstream did not answer within {0} s")]
    UpstreamTimeout(u64),
    #[error("the upstream request failed: {0}")]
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
            Self::InvalidRequest(_) | Self::ModelNotAllowed(_) => StatusCode::BAD_REQUEST,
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
