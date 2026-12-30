use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::Error;
use lumen_store::{ConfirmedCommand, LOCAL_WORKSPACE, NewRepository, Repository, Role};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult, Problem};
use crate::access::{Caller, Proof};
use crate::engine::Engine;
use crate::repo::discover::{self, SuggestedCommand};

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddRepository {
    pub path: String,
    pub main_branch: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmCommand {
    pub argv: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct RepositoryDetail {
    pub repository: Repository,
    pub confirmed: Vec<ConfirmedCommand>,
    pub suggested: Vec<SuggestedCommand>,
}

pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| Error::Storage(e.to_string()).into())
}

fn owned_repository(e: &Engine, caller: &Caller, id: &str) -> Result<Repository, ApiError> {
    caller.require(Role::Admin)?;
    let repository = e.store.repository(LOCAL_WORKSPACE, id)?;
    e.readable_project(caller, &repository.project_id)
        .map_err(|_| Error::NotFound(format!("repository '{id}'")))?;
    Ok(repository)
}

#[utoipa::path(get, path = "/v1/projects/{id}/repositories", params(("id" = String, Path)),
    responses((status = 200, body = Vec<Repository>),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn list_repositories(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<Repository>>> {
    caller.require(Role::Admin)?;
    let project = e.readable_project(&caller, &id)?;
    Ok(Json(e.store.repositories(LOCAL_WORKSPACE, &project.id)?))
}

#[utoipa::path(post, path = "/v1/projects/{id}/repositories", params(("id" = String, Path)),
    request_body = AddRepository,
    responses((status = 201, body = Repository),
        (status = 400, description = "the path is not a git checkout, or the branch does not exist", body = Problem),
        (status = 403, description = "the key is not an admin or the caller did not show who it is", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem),
        (status = 409, description = "the project has this repository, or is archived", body = Problem),
        (status = 422, description = "an unknown or missing field", body = Problem)))]
pub async fn add_repository(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(body): Json<AddRepository>,
) -> ApiResult<(StatusCode, Json<Repository>)> {
    caller.require(Role::Admin)?;
    proof.proven_caller()?;
    let project = e.writable_project(&caller, &id)?;
    let checkout = blocking(move || {
        discover::checkout(&PathBuf::from(body.path), body.main_branch.as_deref())
    })
    .await??;
    let new = NewRepository {
        project_id: project.id,
        path: checkout.path.to_string_lossy().into_owned(),
        main_branch: checkout.main_branch,
    };
    let added = e
        .store
        .add_repository(LOCAL_WORKSPACE, &new, &caller.principal())?;
    Ok((StatusCode::CREATED, Json(added)))
}

#[utoipa::path(get, path = "/v1/repositories/{id}", params(("id" = String, Path)),
    responses((status = 200, description = "the repository, the commands a person confirmed, and the commands found in it", body = RepositoryDetail),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no such repository", body = Problem)))]
pub async fn get_repository(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<RepositoryDetail>> {
    let repository = owned_repository(&e, &caller, &id)?;
    let confirmed = e.store.confirmed_commands(LOCAL_WORKSPACE, &id)?;
    let root = PathBuf::from(&repository.path);
    let suggested = blocking(move || discover::suggested(&root)).await?;
    Ok(Json(RepositoryDetail {
        repository,
        confirmed,
        suggested,
    }))
}

#[utoipa::path(delete, path = "/v1/repositories/{id}", params(("id" = String, Path)),
    responses((status = 204, description = "Lumen forgets the repository and its confirmations; the folder is not touched"),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no such repository", body = Problem)))]
pub async fn remove_repository(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    owned_repository(&e, &caller, &id)?;
    e.store.remove_repository(LOCAL_WORKSPACE, &id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/v1/repositories/{id}/commands", params(("id" = String, Path)),
    request_body = ConfirmCommand,
    responses((status = 201, body = ConfirmedCommand),
        (status = 400, description = "no program, too long, or a character that is not visible", body = Problem),
        (status = 403, description = "the key is not an admin or the caller did not show who it is", body = Problem),
        (status = 404, description = "no such repository", body = Problem),
        (status = 409, description = "the project is archived", body = Problem),
        (status = 422, description = "an unknown or missing field", body = Problem)))]
pub async fn confirm_command(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(body): Json<ConfirmCommand>,
) -> ApiResult<(StatusCode, Json<ConfirmedCommand>)> {
    owned_repository(&e, &caller, &id)?;
    proof.proven_caller()?;
    let confirmed =
        e.store
            .confirm_command(LOCAL_WORKSPACE, &id, &body.argv, &caller.principal())?;
    Ok((StatusCode::CREATED, Json(confirmed)))
}

#[utoipa::path(delete, path = "/v1/repositories/{id}/commands/{command}",
    params(("id" = String, Path), ("command" = String, Path)),
    responses((status = 204, description = "the command asks again"),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no such repository or command", body = Problem)))]
pub async fn withdraw_command(
    State(e): S,
    Extension(caller): C,
    Path((id, command)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    owned_repository(&e, &caller, &id)?;
    e.store.withdraw_command(LOCAL_WORKSPACE, &id, &command)?;
    Ok(StatusCode::NO_CONTENT)
}
