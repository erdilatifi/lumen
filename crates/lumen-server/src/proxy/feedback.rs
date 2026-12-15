use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use lumen_core::Error;

use super::ProxyState;
use super::error::ProxyError;
use crate::feedback::{ClaimFeedbackBody, ClaimFeedbackReply, record_claims};

pub async fn claims(
    State(state): State<Arc<ProxyState>>,
    body: Result<Json<ClaimFeedbackBody>, axum::extract::rejection::JsonRejection>,
) -> Result<(StatusCode, Json<ClaimFeedbackReply>), ProxyError> {
    let Json(body) = body.map_err(|e| ProxyError::InvalidRequest(e.body_text()))?;
    let capture = state.config.capture.clone().ok_or(ProxyError::CaptureOff)?;
    state
        .flush()
        .await
        .map_err(|e| ProxyError::Retrieval(e.to_string()))?;
    let sampling = capture.sampling;
    let store = capture.store;
    let reply = tokio::task::spawn_blocking(move || {
        if store.trace(&body.trace_id)?.is_none() {
            return Err(Error::NotFound(format!(
                "trace '{}' is unknown here; a trace exists only for a reply that carried evidence, and expires with the retention period",
                body.trace_id
            )));
        }
        record_claims(&store, &sampling, &body)
    })
    .await
    .map_err(|e| ProxyError::Retrieval(e.to_string()))?
    .map_err(|e| match e {
        Error::NotFound(what) => ProxyError::FeedbackTarget(what),
        Error::Invalid(m) => ProxyError::InvalidRequest(m),
        other => ProxyError::Retrieval(other.to_string()),
    })?;
    Ok((StatusCode::CREATED, Json(reply)))
}
