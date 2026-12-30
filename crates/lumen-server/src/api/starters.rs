use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiResult, Problem};
use super::guard::admit;
use super::outputs::{OutputText, shown};
use crate::access::Caller;
use crate::engine::Engine;
use crate::starters::{Starter, StarterRun, load_starters};

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Serialize, ToSchema)]
pub struct StarterResult {
    #[serde(flatten)]
    pub made: OutputText,
    pub notes: Vec<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct ReviseOutput {
    pub after: String,
    pub request: String,
}

#[utoipa::path(get, path = "/v1/starters",
    responses((status = 200, description = "the tasks of the start screen, in their order", body = Vec<Starter>)))]
pub async fn list_starters(State(e): S) -> ApiResult<Json<Vec<Starter>>> {
    Ok(Json(load_starters(&e.config.configs_dir)?))
}

#[utoipa::path(post, path = "/v1/starters/{id}/run", params(("id" = String, Path)), request_body = StarterRun,
    responses((status = 201, description = "the result is saved in the project; `notes` say how it was made", body = StarterResult),
        (status = 400, description = "a field or a file is missing", body = Problem),
        (status = 403, description = "the key is not an editor, or no AI model may read the project", body = Problem),
        (status = 404, description = "no such starter, no project or file this caller may use, or no answer in the files", body = Problem),
        (status = 502, description = "the AI model failed or sent no text; nothing was saved", body = Problem),
        (status = 503, description = "no AI model is connected", body = Problem)))]
pub async fn run_starter(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(run): Json<StarterRun>,
) -> ApiResult<(StatusCode, Json<StarterResult>)> {
    let starter = e.starter(&id)?;
    admit(&e)?;
    let made = e.run_starter(&caller, &starter, &run).await?;
    let current = made.output.current_version_id.clone();
    let result = StarterResult {
        made: shown(&e, &caller, made.output, &current)?,
        notes: made.notes,
    };
    Ok((StatusCode::CREATED, Json(result)))
}

#[utoipa::path(post, path = "/v1/outputs/{id}/revise", params(("id" = String, Path)), request_body = ReviseOutput,
    responses((status = 201, description = "the AI model wrote the newest version from version `after`, and every earlier version is kept", body = OutputText),
        (status = 400, description = "the request is empty, or the text is too long", body = Problem),
        (status = 403, description = "the key is not an editor, or no AI model may read the project", body = Problem),
        (status = 404, description = "no result this caller may use", body = Problem),
        (status = 409, description = "`after` is not the newest version", body = Problem),
        (status = 502, description = "the AI model failed or sent text of another form; nothing was changed", body = Problem),
        (status = 503, description = "no AI model is connected", body = Problem)))]
pub async fn revise_output(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<ReviseOutput>,
) -> ApiResult<(StatusCode, Json<OutputText>)> {
    admit(&e)?;
    let changed = e
        .revise_output(&caller, &id, &body.after, &body.request)
        .await?;
    let current = changed.current_version_id.clone();
    Ok((
        StatusCode::CREATED,
        Json(shown(&e, &caller, changed, &current)?),
    ))
}
