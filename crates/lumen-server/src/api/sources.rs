use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_store::{
    DEFAULT_PROJECT, ErasedText, ItemCounts, ItemState, LOCAL_WORKSPACE, Role, Source, SourceStatus,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::error::{ApiResult, Problem};
use crate::access::Caller;
use crate::engine::Engine;
use crate::sources::{FolderEstimate, Reading, SyncState};

const PAGE: usize = 50;
const MAX_PAGE: usize = 200;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FolderState {
    Reading,
    Ready,
    Stopped,
    NotReachable,
}

#[derive(Serialize, ToSchema)]
pub struct ConnectedFolder {
    pub id: String,
    pub collection_id: String,
    pub name: String,
    pub location: Option<String>,
    pub state: FolderState,
    pub problem: Option<String>,
    pub reading: Option<Reading>,
    pub counts: ItemCounts,
    pub last_sync_at: Option<i64>,
}

#[derive(Deserialize, ToSchema)]
pub struct FolderBody {
    pub collection: String,
    pub location: String,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FolderQuery {
    collection: String,
}

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileState {
    Partial,
    Skipped,
    Failed,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FileQuery {
    state: FileState,
    offset: Option<usize>,
    limit: Option<usize>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SyncQuery {
    path: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct FolderFile {
    pub path: String,
    pub reason: Option<String>,
}

const ASK_AN_ADMIN: &str = "Lumen could not read on. An admin can see the reason.";

fn shown(e: &Engine, caller: &Caller, source: Source) -> ApiResult<ConnectedFolder> {
    let admin = caller.require(Role::Admin).is_ok();
    let (reading, problem) = match e.syncs().get(&source.id) {
        Some(SyncState::Reading(reading)) => (Some(*reading), None),
        Some(SyncState::Stopped(problem)) if admin => (None, Some(problem.clone())),
        Some(SyncState::Stopped(_)) => (None, Some(ASK_AN_ADMIN.into())),
        None => (None, None),
    };
    let last_run = e.store.sync_runs(LOCAL_WORKSPACE, &source.id, 1)?;
    let cut_off = last_run.first().is_none_or(|run| run.ended_at.is_none());
    let state = match source.status {
        _ if reading.is_some() => FolderState::Reading,
        _ if cut_off => FolderState::Stopped,
        SourceStatus::NotReachable => FolderState::NotReachable,
        _ => FolderState::Ready,
    };
    Ok(ConnectedFolder {
        counts: e.store.item_counts(LOCAL_WORKSPACE, &source.id)?,
        name: crate::sources::folder_name(&source.location).to_string(),
        location: admin.then_some(source.location),
        id: source.id,
        collection_id: source.collection_id,
        state,
        problem,
        reading,
        last_sync_at: source.last_sync_at,
    })
}

#[utoipa::path(get, path = "/v1/sources", params(FolderQuery),
    responses((status = 200, body = Vec<ConnectedFolder>),
        (status = 404, description = "no collection this caller may read", body = Problem)))]
pub async fn list_sources(
    State(e): S,
    Extension(caller): C,
    Query(q): Query<FolderQuery>,
) -> ApiResult<Json<Vec<ConnectedFolder>>> {
    let collection = e.readable(&caller, &q.collection)?;
    let sources = e.store.sources_of(LOCAL_WORKSPACE, &collection.id)?;
    let folders = sources.into_iter().map(|s| shown(&e, &caller, s));
    Ok(Json(folders.collect::<ApiResult<_>>()?))
}

#[utoipa::path(post, path = "/v1/sources", request_body = FolderBody,
    responses((status = 201, description = "the folder is connected and is being read", body = ConnectedFolder),
        (status = 400, description = "the folder cannot be added", body = Problem),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no collection this caller may use", body = Problem)))]
pub async fn create_source(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<FolderBody>,
) -> ApiResult<(StatusCode, Json<ConnectedFolder>)> {
    let collection = e.administrable(&caller, &body.collection)?;
    let source = e.add_folder(
        &collection,
        &body.location,
        LOCAL_WORKSPACE,
        DEFAULT_PROJECT,
        &caller.principal(),
    )?;
    Ok((StatusCode::CREATED, Json(shown(&e, &caller, source)?)))
}

#[utoipa::path(post, path = "/v1/sources/estimate", request_body = FolderBody,
    responses((status = 200, description = "what adding the folder would read; nothing is added", body = FolderEstimate),
        (status = 400, description = "the folder cannot be added", body = Problem),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no collection this caller may use", body = Problem)))]
pub async fn estimate_source(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<FolderBody>,
) -> ApiResult<Json<FolderEstimate>> {
    let collection = e.administrable(&caller, &body.collection)?;
    Ok(Json(
        e.estimate_folder(&collection, &body.location, LOCAL_WORKSPACE)
            .await?,
    ))
}

#[utoipa::path(get, path = "/v1/sources/{id}", params(("id" = String, Path)),
    responses((status = 200, body = ConnectedFolder),
        (status = 404, description = "no source this caller may read", body = Problem)))]
pub async fn get_source(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ConnectedFolder>> {
    let source = e.readable_source(&caller, &id)?;
    Ok(Json(shown(&e, &caller, source)?))
}

#[utoipa::path(delete, path = "/v1/sources/{id}", params(("id" = String, Path)),
    responses((status = 204, description = "documents that only this source holds are out of search; the files on disk are not touched"),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no source this caller may read", body = Problem)))]
pub async fn delete_source(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let source = e.administrable_source(&caller, &id)?;
    e.delete_source(&source).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/v1/collections/{id}/erase-removed", params(("id" = String, Path)),
    responses((status = 200, description = "the stored text of removed documents is gone; `copies` names database copies that still hold it, and `log_cleaned` is false when another program was reading the database", body = ErasedText),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no collection this caller may read", body = Problem)))]
pub async fn erase_removed_text(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ErasedText>> {
    let collection = e.administrable(&caller, &id)?;
    Ok(Json(e.erase_removed_text(&collection).await?))
}

#[utoipa::path(get, path = "/v1/sources/{id}/files", params(("id" = String, Path), FileQuery),
    responses((status = 200, description = "files that were not or not fully read, with the reason", body = Vec<FolderFile>),
        (status = 404, description = "no source this caller may read", body = Problem)))]
pub async fn list_source_files(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(q): Query<FileQuery>,
) -> ApiResult<Json<Vec<FolderFile>>> {
    let source = e.readable_source(&caller, &id)?;
    let state = match q.state {
        FileState::Partial => ItemState::Partial,
        FileState::Skipped => ItemState::Skipped,
        FileState::Failed => ItemState::Failed,
    };
    let limit = q.limit.unwrap_or(PAGE).min(MAX_PAGE);
    let offset = q.offset.unwrap_or_default();
    let items = e
        .store
        .items_in(LOCAL_WORKSPACE, &source.id, state, offset, limit)?;
    let files = items.into_iter().map(|i| FolderFile {
        path: i.path,
        reason: i.reason,
    });
    Ok(Json(files.collect()))
}

#[utoipa::path(post, path = "/v1/sources/{id}/sync", params(("id" = String, Path), SyncQuery),
    responses((status = 202, description = "the folder is checked again and files that were not read are tried again; with a path only that file is read, unless the whole folder has to be checked first", body = ConnectedFolder),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no source this caller may read", body = Problem)))]
pub async fn sync_source(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(q): Query<SyncQuery>,
) -> ApiResult<(StatusCode, Json<ConnectedFolder>)> {
    let source = e.administrable_source(&caller, &id)?;
    e.start_source_sync(&source, q.path);
    Ok((StatusCode::ACCEPTED, Json(shown(&e, &caller, source)?)))
}
