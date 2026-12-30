use std::path::Path as FilePath;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, now_ms};
use lumen_store::{
    DeletedProject, LOCAL_WORKSPACE, NewProject, NewProjectCollection, Project, ProjectAccess,
    ProjectChange, ProjectCollection, ProjectHoldings, ProjectStatus, Role,
};
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult, Problem};
use crate::access::{Caller, Proof};
use crate::engine::Engine;
use crate::erasure::ProjectErased;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProject {
    pub name: String,
    #[serde(default)]
    pub goal: String,
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub llm_policy: LlmPolicy,
    pub default_connection_id: Option<String>,
}

pub(super) fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    value: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(value).map(Some)
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProject {
    pub name: Option<String>,
    pub goal: Option<String>,
    pub instructions: Option<String>,
    pub llm_policy: Option<LlmPolicy>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub default_connection_id: Option<Option<String>>,
    pub status: Option<ProjectStatus>,
    #[serde(default)]
    pub accept_imported: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProjectCollection {
    pub display_name: String,
    pub llm_policy: Option<LlmPolicy>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkCollection {
    pub access: ProjectAccess,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectCollections {
    pub collections: Vec<ProjectCollection>,
    pub hidden: usize,
}

#[utoipa::path(get, path = "/v1/projects", responses((status = 200, body = Vec<Project>)))]
pub async fn list_projects(State(e): S, Extension(caller): C) -> ApiResult<Json<Vec<Project>>> {
    Ok(Json(e.readable_projects(&caller)?))
}

#[utoipa::path(post, path = "/v1/projects", request_body = CreateProject,
    responses((status = 201, body = Project),
        (status = 400, description = "the body is not JSON, or a field is empty or too long", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no connection this caller may use", body = Problem),
        (status = 422, description = "a field is missing, unknown, or has a value it cannot have", body = Problem)))]
pub async fn create_project(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<CreateProject>,
) -> ApiResult<(StatusCode, Json<Project>)> {
    caller.require(Role::Editor)?;
    if let Some(connection) = &body.default_connection_id {
        e.check_connection(&caller, connection)?;
    }
    let new = NewProject {
        name: body.name,
        goal: body.goal,
        instructions: body.instructions,
        llm_policy: body.llm_policy,
        default_connection_id: body.default_connection_id,
    };
    let project = e
        .store
        .create_project(LOCAL_WORKSPACE, &new, &caller.principal())?;
    Ok((StatusCode::CREATED, Json(project)))
}

#[utoipa::path(get, path = "/v1/projects/{id}", params(("id" = String, Path)),
    responses((status = 200, body = Project),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn get_project(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Project>> {
    Ok(Json(e.readable_project(&caller, &id)?))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetProjectFolder {
    pub path: String,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectFolderView {
    pub path: Option<String>,
}

#[utoipa::path(get, path = "/v1/projects/{id}/folder", params(("id" = String, Path)),
    responses((status = 200, description = "the folder a task may work in, or null", body = ProjectFolderView),
        (status = 403, description = "the key is not the owner or an admin in group '*'", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn get_project_folder(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ProjectFolderView>> {
    caller.require_everything()?;
    let project = e.readable_project(&caller, &id)?;
    let folder = e.store.project_folder(LOCAL_WORKSPACE, &project.id)?;
    Ok(Json(ProjectFolderView {
        path: folder.map(|folder| folder.path),
    }))
}

#[utoipa::path(put, path = "/v1/projects/{id}/folder", params(("id" = String, Path)),
    request_body = SetProjectFolder,
    responses((status = 200, body = ProjectFolderView),
        (status = 400, description = "the path is not the full path of a folder", body = Problem),
        (status = 403, description = "not an admin in group '*', no key or start secret, or a folder of Lumen itself", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem),
        (status = 409, description = "the project is archived", body = Problem)))]
pub async fn set_project_folder(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(body): Json<SetProjectFolder>,
) -> ApiResult<Json<ProjectFolderView>> {
    caller.require_everything()?;
    proof.proven_caller()?;
    let project = e.writable_project(&caller, &id)?;
    let path = folder_path(&e, &body.path)?;
    let folder =
        e.store
            .set_project_folder(LOCAL_WORKSPACE, &project.id, &path, &caller.principal())?;
    Ok(Json(ProjectFolderView {
        path: Some(folder.path),
    }))
}

#[utoipa::path(delete, path = "/v1/projects/{id}/folder", params(("id" = String, Path)),
    responses((status = 204, description = "tasks of this project no longer get file tools"),
        (status = 403, description = "not an admin in group '*', or no key or start secret", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn clear_project_folder(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    caller.require_everything()?;
    proof.proven_caller()?;
    let project = e.writable_project(&caller, &id)?;
    e.store.clear_project_folder(LOCAL_WORKSPACE, &project.id)?;
    Ok(StatusCode::NO_CONTENT)
}

fn folder_path(engine: &Engine, asked: &str) -> Result<String, Error> {
    let refused = || Error::Invalid("give the full path of a folder on this computer".into());
    let asked = FilePath::new(asked);
    if !asked.is_absolute() {
        return Err(refused());
    }
    let folder = engine.project_folder(asked).map_err(|error| match error {
        Error::Io(_) => refused(),
        other => other,
    })?;
    folder
        .root()
        .to_str()
        .map(str::to_owned)
        .ok_or_else(refused)
}

#[utoipa::path(patch, path = "/v1/projects/{id}", params(("id" = String, Path)), request_body = UpdateProject,
    responses((status = 200, body = Project),
        (status = 400, description = "the body is not JSON, a field is empty or too long, or the default project would be archived", body = Problem),
        (status = 403, description = "the key is not an editor, or not an admin when it changes the LLM policy, or the caller accepts imported text without showing who it is", body = Problem),
        (status = 404, description = "no project or connection this caller may use", body = Problem),
        (status = 422, description = "an unknown field, or a value a field cannot have", body = Problem)))]
pub async fn update_project(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(body): Json<UpdateProject>,
) -> ApiResult<Json<Project>> {
    let project = e.writable_project(&caller, &id)?;
    if body.accept_imported {
        proof.proven_caller()?;
    }
    if body.llm_policy.is_some() {
        caller.require(Role::Admin)?;
    }
    if let Some(Some(connection)) = &body.default_connection_id {
        e.check_connection(&caller, connection)?;
    }
    let change = ProjectChange {
        name: body.name,
        goal: body.goal,
        instructions: body.instructions,
        llm_policy: body.llm_policy,
        default_connection_id: body.default_connection_id,
        status: body.status,
        accept_imported: body.accept_imported,
    };
    Ok(Json(e.store.update_project(
        LOCAL_WORKSPACE,
        &project.id,
        &change,
    )?))
}

#[utoipa::path(delete, path = "/v1/projects/{id}", params(("id" = String, Path)),
    responses((status = 204, description = "the project is no longer listed; its text stays stored until the project is erased; its collections stay"),
        (status = 400, description = "the default project cannot be deleted", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn delete_project(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let project = e.writable_project(&caller, &id)?;
    e.store.delete_project(LOCAL_WORKSPACE, &project.id)?;
    tokio::task::spawn_blocking(move || e.changes.clean_up())
        .await
        .map_err(|error| Error::Storage(error.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErasePreview {
    #[serde(flatten)]
    pub holdings: ProjectHoldings,
    pub task_copies: usize,
    pub kept: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct EraseProject {
    pub name: String,
    pub seen: String,
    #[serde(default)]
    pub collections: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UndoRanking {
    pub champion: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RankingUndone {
    pub id: String,
}

#[utoipa::path(post, path = "/v1/projects/{id}/ranking/undo", params(("id" = String, Path)), request_body = UndoRanking,
    responses((status = 200, description = "the project's search order is what it was before the named one", body = RankingUndone),
        (status = 403, description = "the caller is not an editor or did not show who it is", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem),
        (status = 409, description = "the named order is no longer in use, or the project is archived", body = Problem),
        (status = 422, description = "an unknown or missing field", body = Problem)))]
pub async fn undo_ranking(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(wanted): Json<UndoRanking>,
) -> ApiResult<Json<RankingUndone>> {
    caller.require(Role::Editor)?;
    proof.proven_caller()?;
    let project = e.writable_project(&caller, &id)?;
    let id = e.store.undo_project_ranking(
        LOCAL_WORKSPACE,
        &project.id,
        &wanted.champion,
        &caller.principal(),
        now_ms(),
    )?;
    Ok(Json(RankingUndone { id }))
}

#[utoipa::path(get, path = "/v1/deleted-projects",
    responses((status = 200, description = "deleted projects whose text is still stored", body = Vec<DeletedProject>),
        (status = 403, description = "the caller is not an admin", body = Problem)))]
pub async fn list_deleted_projects(
    State(e): S,
    Extension(caller): C,
) -> ApiResult<Json<Vec<DeletedProject>>> {
    caller.require_everything()?;
    Ok(Json(e.store.deleted_projects(LOCAL_WORKSPACE)?))
}

#[utoipa::path(get, path = "/v1/projects/{id}/erase-preview", params(("id" = String, Path)),
    responses((status = 200, description = "what erasing the project removes and what keeps the text", body = ErasePreview),
        (status = 403, description = "the caller is not an admin", body = Problem),
        (status = 404, description = "no such project", body = Problem)))]
pub async fn preview_erase(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ErasePreview>> {
    caller.require_everything()?;
    Ok(Json(ErasePreview {
        holdings: e.store.project_holdings(LOCAL_WORKSPACE, &id)?,
        task_copies: e.worktrees(&id)?.held()?.len(),
        kept: e.kept_after_erasing()?,
    }))
}

#[utoipa::path(post, path = "/v1/projects/{id}/erase", params(("id" = String, Path)), request_body = EraseProject,
    responses((status = 200, description = "the project and its text are erased, or finished is false and the next start goes on", body = ProjectErased),
        (status = 400, description = "the name does not match, or the default project", body = Problem),
        (status = 403, description = "the caller is not an admin or did not show who it is", body = Problem),
        (status = 404, description = "no such project", body = Problem),
        (status = 409, description = "the project changed since the preview; nothing is erased", body = Problem)))]
pub async fn erase_project(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(wanted): Json<EraseProject>,
) -> ApiResult<Json<ProjectErased>> {
    caller.require_everything()?;
    proof.proven_caller()?;
    e.store.begin_project_erasure(
        LOCAL_WORKSPACE,
        &id,
        &wanted.name,
        &wanted.collections,
        &wanted.seen,
    )?;
    Ok(Json(e.finish_erasing(&id).await?))
}

#[utoipa::path(get, path = "/v1/projects/{id}/collections", params(("id" = String, Path)),
    responses((status = 200, description = "the linked collections this caller may read, and how many links to other collections there are", body = ProjectCollections),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn list_project_collections(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ProjectCollections>> {
    let project = e.readable_project(&caller, &id)?;
    let (collections, hidden): (Vec<_>, Vec<_>) = e
        .store
        .project_collections(LOCAL_WORKSPACE, &project.id)?
        .into_iter()
        .partition(|l| caller.can_read(&l.collection));
    Ok(Json(ProjectCollections {
        collections,
        hidden: hidden.len(),
    }))
}

#[utoipa::path(post, path = "/v1/projects/{id}/collections", params(("id" = String, Path)), request_body = CreateProjectCollection,
    responses((status = 201, description = "a new collection of this project only, with the LLM policy of the project when none is named", body = ProjectCollection),
        (status = 400, description = "the body is not JSON, or the name is empty or too long", body = Problem),
        (status = 403, description = "the key is not an editor, or the LLM policy is looser than that of the project", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem),
        (status = 409, description = "the project is archived", body = Problem),
        (status = 422, description = "a field is missing, unknown, or has a value it cannot have", body = Problem)))]
pub async fn create_project_collection(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<CreateProjectCollection>,
) -> ApiResult<(StatusCode, Json<ProjectCollection>)> {
    let project = e.writable_project(&caller, &id)?;
    let new = NewProjectCollection {
        display_name: body.display_name,
        llm_policy: body.llm_policy.unwrap_or(project.llm_policy),
        read_groups: caller.groups_for_new_collection(),
    };
    let created = e
        .store
        .create_project_collection(LOCAL_WORKSPACE, &project.id, &new)?;
    Ok((StatusCode::CREATED, Json(created)))
}

#[utoipa::path(put, path = "/v1/projects/{id}/collections/{collection}",
    params(("id" = String, Path), ("collection" = String, Path, description = "id or name")), request_body = LinkCollection,
    responses((status = 204, description = "the collection is linked with this access"),
        (status = 400, description = "the body is not JSON", body = Problem),
        (status = 403, description = "the key is not an editor, or the LLM policy of the collection is looser than that of the project", body = Problem),
        (status = 404, description = "no project or collection this caller may use", body = Problem),
        (status = 409, description = "the project is archived", body = Problem),
        (status = 422, description = "`access` is missing or is neither `read` nor `write`, or a field is unknown", body = Problem)))]
pub async fn link_collection(
    State(e): S,
    Extension(caller): C,
    Path((id, collection)): Path<(String, String)>,
    Json(body): Json<LinkCollection>,
) -> ApiResult<StatusCode> {
    let project = e.writable_project(&caller, &id)?;
    let c = e.writable(&caller, &collection)?;
    e.store
        .link_collection(LOCAL_WORKSPACE, &project.id, &c.id, body.access)?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/v1/projects/{id}/collections/{collection}",
    params(("id" = String, Path), ("collection" = String, Path, description = "id or name")),
    responses((status = 204, description = "the link is gone, also when this caller may not read the collection; the collection stays"),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no project this caller may use, or no such link", body = Problem)))]
pub async fn unlink_collection(
    State(e): S,
    Extension(caller): C,
    Path((id, collection)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let project = e.writable_project(&caller, &id)?;
    let removed = match e.store.collection(&collection)? {
        Some(c) => e
            .store
            .unlink_collection(LOCAL_WORKSPACE, &project.id, &c.id)?,
        None => false,
    };
    if !removed {
        return Err(ApiError::not_found(format!(
            "collection '{collection}' is not linked to this project"
        )));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/v1/projects/{id}/hidden-collections", params(("id" = String, Path)),
    responses((status = 204, description = "the project has no more links to collections this caller may not read; the collections stay"),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn unlink_hidden_collections(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let project = e.writable_project(&caller, &id)?;
    for linked in e.store.project_collections(LOCAL_WORKSPACE, &project.id)? {
        if !caller.can_read(&linked.collection) {
            e.store
                .unlink_collection(LOCAL_WORKSPACE, &project.id, &linked.collection.id)?;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}
