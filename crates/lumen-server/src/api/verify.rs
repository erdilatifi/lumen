use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use lumen_verify::request::parse;
use lumen_verify::{Checker, Limits, Report, VerifyError};

use super::error::{ApiError, ApiResult};
use crate::engine::Engine;

fn problem(e: VerifyError) -> ApiError {
    ApiError::new(
        StatusCode::from_u16(e.status()).unwrap_or(StatusCode::BAD_REQUEST),
        e.to_string(),
    )
}

#[utoipa::path(post, path = "/v1/verify", request_body = lumen_verify::Request,
    responses((status = 200, description = "a lumen-verify/0.1 report", body = Report)))]
pub async fn verify(State(e): State<Arc<Engine>>, body: Bytes) -> ApiResult<Json<Report>> {
    let limits = Limits::default();
    let request = parse(&body, &limits).map_err(problem)?;
    let verifier = e.verifier(&e.config.pipeline.verify.model).await?;
    let checker = Checker::new(verifier, None);
    let outcome = tokio::task::spawn_blocking(move || checker.check(&request, &limits))
        .await
        .map_err(|err| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?
        .map_err(problem)?;
    Ok(Json(outcome.report))
}
