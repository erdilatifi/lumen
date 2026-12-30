use std::sync::Arc;

use axum::extract::{Path, State};
use axum::{Extension, Json};
use lumen_core::now_ms;
use lumen_store::{LOCAL_WORKSPACE, ProjectLearned};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiResult, Problem};
use crate::access::{Caller, Proof};
use crate::engine::Engine;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Serialize, ToSchema)]
pub struct Learned {
    pub available: bool,
    #[serde(flatten)]
    pub learned: ProjectLearned,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SwitchLearning {
    pub enabled: bool,
}

fn learned_now(engine: &Engine, project: &str) -> ApiResult<Json<Learned>> {
    Ok(Json(Learned {
        available: engine.config.consolidation.project_ranking,
        learned: engine.store.project_learned(LOCAL_WORKSPACE, project)?,
    }))
}

#[utoipa::path(get, path = "/v1/projects/{id}/learned", params(("id" = String, Path)),
    responses((status = 200, description = "what Lumen learned in this project since the last reset, newest change first; `available` is false when project learning is off for the whole server", body = Learned),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn project_learned(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Learned>> {
    learned_now(&e, &e.readable_project(&caller, &id)?.id)
}

#[utoipa::path(put, path = "/v1/projects/{id}/learned/enabled", params(("id" = String, Path)), request_body = SwitchLearning,
    responses((status = 200, description = "learning is on or off for this project; while it is off its own search order is not used and this project does not learn from what is done in that time; the collections it uses still learn from its answers", body = Learned),
        (status = 403, description = "the caller is not an editor or did not show who it is", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem),
        (status = 422, description = "an unknown or missing field", body = Problem)))]
pub async fn switch_learning(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(wanted): Json<SwitchLearning>,
) -> ApiResult<Json<Learned>> {
    proof.proven_caller()?;
    let project = e.writable_project(&caller, &id)?;
    e.store
        .set_project_learning(LOCAL_WORKSPACE, &project.id, wanted.enabled, now_ms())?;
    learned_now(&e, &project.id)
}

#[utoipa::path(delete, path = "/v1/projects/{id}/learned", params(("id" = String, Path)),
    responses((status = 200, description = "what was learned for this project is gone and this project does not learn again from anything done before now; the collections it uses keep what they learned and still learn from its answers, answers and feedback stay, and the switch keeps its position", body = Learned),
        (status = 403, description = "the caller is not an editor or did not show who it is", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn reset_learning(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
) -> ApiResult<Json<Learned>> {
    proof.proven_caller()?;
    let project = e.writable_project(&caller, &id)?;
    e.store
        .reset_project_learning(LOCAL_WORKSPACE, &project.id, now_ms())?;
    learned_now(&e, &project.id)
}
