use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_certify::{CertifyError, Item, Labels, RunDir, check_reviewer, reviewer_order};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult};
use super::verify::problem;
use crate::access::Caller;
use crate::engine::Engine;
use lumen_store::Role;

#[derive(Deserialize)]
pub struct ReviewerQuery {
    reviewer: String,
}

#[derive(Serialize, ToSchema)]
pub struct Assignment {
    pub items: Vec<Item>,
    pub labels: Labels,
}

fn mounted(e: &Engine) -> ApiResult<&RunDir> {
    e.certification
        .get()
        .and_then(|c| c.run.as_ref())
        .ok_or_else(|| {
            problem(
                StatusCode::NOT_FOUND,
                "certify/no-run",
                "no certification run is mounted; start the server with lumen serve --certify <run-dir>",
            )
        })
}

fn invalid(e: CertifyError) -> ApiError {
    let status = match e {
        CertifyError::Io { .. } => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    };
    problem(status, e.kind(), e.to_string())
}

#[utoipa::path(get, path = "/v1/certify/items", params(("reviewer" = String, Query, description = "reviewer name, [a-z0-9-]{1,32}")),
    responses((status = 200, description = "the blind items in this reviewer's order and this reviewer's saved labels; no verdict, score or control marker", body = Assignment),
        (status = 400, description = "certify/invalid: the reviewer name is not [a-z0-9-]{1,32}", body = super::error::Problem),
        (status = 404, description = "certify/no-run: the server was not started with --certify", body = super::error::Problem)))]
pub async fn items(
    State(e): State<Arc<Engine>>,
    Query(q): Query<ReviewerQuery>,
) -> ApiResult<Json<Assignment>> {
    let run = mounted(&e)?;
    let labels = run.labels(&q.reviewer).map_err(invalid)?;
    let items = reviewer_order(run.items().map_err(invalid)?, &q.reviewer);
    Ok(Json(Assignment { items, labels }))
}

#[utoipa::path(put, path = "/v1/certify/labels/{reviewer}", params(("reviewer" = String, Path)), request_body = Labels,
    responses((status = 204, description = "the whole label file is written atomically"),
        (status = 400, description = "certify/invalid: bad reviewer name, a reviewer that does not match the path, an unknown item or a sentence out of range", body = super::error::Problem),
        (status = 404, description = "certify/no-run: the server was not started with --certify", body = super::error::Problem)))]
pub async fn save_labels(
    State(e): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
    Path(reviewer): Path<String>,
    Json(labels): Json<Labels>,
) -> ApiResult<StatusCode> {
    caller.require(Role::Editor)?;
    let run = mounted(&e)?;
    check_reviewer(&reviewer).map_err(invalid)?;
    if labels.reviewer != reviewer {
        return Err(problem(
            StatusCode::BAD_REQUEST,
            "certify/invalid",
            format!(
                "labels are for reviewer '{}' but the path names '{reviewer}'",
                labels.reviewer
            ),
        ));
    }
    let items = run.items().map_err(invalid)?;
    run.save_labels(&labels, &items).map_err(invalid)?;
    Ok(StatusCode::NO_CONTENT)
}
