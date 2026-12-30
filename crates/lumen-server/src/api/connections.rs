use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::Error;
use lumen_core::types::{LlmPolicy, ModelOffer};
use lumen_store::{Connection, ConnectionStatus, LOCAL_WORKSPACE};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult};
use super::routes::owner_only;
use crate::access::Caller;
use crate::connections::{ConnectionChange, ConnectionInput, Saved};
use crate::engine::Engine;
use crate::secrets::Secret;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

const CONNECTION: &str = "the connection";

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewConnectionBody {
    pub provider: String,
    pub label: Option<String>,
    pub base_url: Option<String>,
    pub model: Option<String>,
    #[schema(write_only)]
    pub key: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConnectionChangeBody {
    pub label: Option<String>,
    pub model: Option<String>,
    #[schema(write_only)]
    pub key: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ConnectionView {
    #[serde(flatten)]
    pub connection: Connection,
    pub model: Option<String>,
    pub problem: Option<String>,
    pub notice: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ConnectionRemoved {
    pub notice: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectConnection {
    pub id: String,
    pub label: String,
    pub provider: String,
    pub model: String,
    pub local: bool,
    pub status: ConnectionStatus,
}

fn view(e: &Engine, saved: Saved) -> Json<ConnectionView> {
    Json(shown(e, saved.connection, saved.notice))
}

fn shown(e: &Engine, connection: Connection, notice: Option<&str>) -> ConnectionView {
    ConnectionView {
        model: connection.model().map(String::from),
        problem: e.connection_problem(&connection),
        notice: notice.map(String::from),
        connection,
    }
}

pub(super) fn read<T>(body: Result<Json<T>, JsonRejection>, what: &str) -> ApiResult<T> {
    body.map(|Json(body)| body).map_err(|rejection| {
        ApiError::new(
            rejection.status(),
            format!("{what} could not be read; send a JSON object with the fields of the API description"),
        )
    })
}

pub(super) fn filled(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

pub(super) fn secret(key: Option<String>) -> lumen_core::Result<Option<Secret>> {
    key.filter(|k| !k.is_empty()).map(Secret::new).transpose()
}

pub(super) async fn to_the_end<T: Send + 'static>(
    work: impl Future<Output = lumen_core::Result<T>> + Send + 'static,
    what: &str,
) -> ApiResult<T> {
    Ok(tokio::spawn(work)
        .await
        .map_err(|_| Error::Storage(format!("{what} could not be changed")))??)
}

#[utoipa::path(get, path = "/v1/connections", responses((status = 200, body = Vec<ConnectionView>)))]
pub async fn list_connections(
    State(e): S,
    Extension(caller): C,
) -> ApiResult<Json<Vec<ConnectionView>>> {
    owner_only(&caller)?;
    let saved = e.store.connections(LOCAL_WORKSPACE)?;
    Ok(Json(
        saved.into_iter().map(|c| shown(&e, c, None)).collect(),
    ))
}

#[utoipa::path(post, path = "/v1/connections", request_body = NewConnectionBody, responses(
    (status = 201, body = ConnectionView),
    (status = 400, body = super::error::Problem),
    (status = 403, body = super::error::Problem)))]
pub async fn add_connection(
    State(e): S,
    Extension(caller): C,
    body: Result<Json<NewConnectionBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<ConnectionView>)> {
    owner_only(&caller)?;
    let body = read(body, CONNECTION)?;
    let input = ConnectionInput {
        provider: body.provider.trim().into(),
        label: filled(body.label),
        base_url: filled(body.base_url),
        model: filled(body.model),
        key: secret(body.key)?,
    };
    let engine = e.clone();
    let saved = to_the_end(
        async move { engine.add_connection(&caller, input).await },
        CONNECTION,
    )
    .await?;
    Ok((StatusCode::CREATED, view(&e, saved)))
}

#[utoipa::path(patch, path = "/v1/connections/{id}", params(("id" = String, Path)), request_body = ConnectionChangeBody,
    responses((status = 200, body = ConnectionView), (status = 400, body = super::error::Problem), (status = 404, body = super::error::Problem),
        (status = 409, body = super::error::Problem)))]
pub async fn change_connection(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    body: Result<Json<ConnectionChangeBody>, JsonRejection>,
) -> ApiResult<Json<ConnectionView>> {
    owner_only(&caller)?;
    let body = read(body, CONNECTION)?;
    let change = ConnectionChange {
        label: filled(body.label),
        model: filled(body.model),
        key: secret(body.key)?,
    };
    let engine = e.clone();
    let saved = to_the_end(
        async move { engine.change_connection(&id, change).await },
        CONNECTION,
    )
    .await?;
    Ok(view(&e, saved))
}

#[utoipa::path(delete, path = "/v1/connections/{id}", params(("id" = String, Path)),
    responses((status = 200, body = ConnectionRemoved), (status = 404, body = super::error::Problem)))]
pub async fn remove_connection(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ConnectionRemoved>> {
    owner_only(&caller)?;
    let notice = to_the_end(async move { e.remove_connection(&id).await }, CONNECTION).await?;
    Ok(Json(ConnectionRemoved {
        notice: notice.map(String::from),
    }))
}

#[utoipa::path(post, path = "/v1/connections/{id}/test", params(("id" = String, Path)),
    responses((status = 200, body = ConnectionView), (status = 404, body = super::error::Problem)))]
pub async fn test_connection(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ConnectionView>> {
    owner_only(&caller)?;
    let engine = e.clone();
    let connection =
        to_the_end(async move { engine.test_connection(&id).await }, CONNECTION).await?;
    Ok(Json(shown(&e, connection, None)))
}

#[utoipa::path(get, path = "/v1/projects/{id}/models", params(("id" = String, Path)),
    responses((status = 200, body = Vec<ModelOffer>), (status = 404, body = super::error::Problem)))]
pub async fn project_models(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<ModelOffer>>> {
    owner_only(&caller)?;
    let project = e
        .store
        .project(LOCAL_WORKSPACE, &id)?
        .ok_or_else(|| ApiError::not_found(format!("project '{id}'")))?;
    Ok(Json(e.llm.offers(project.llm_policy).await))
}

#[utoipa::path(get, path = "/v1/projects/{id}/connections", params(("id" = String, Path)),
    responses((status = 200, description = "the connections this caller may make the default of the project, with their models; a local_only or ask_each_time project gets no online one", body = Vec<ProjectConnection>), (status = 404, description = "no project this caller may use", body = super::error::Problem)))]
pub async fn project_connections(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<ProjectConnection>>> {
    let project = e.readable_project(&caller, &id)?;
    let live = e.llm.statuses();
    let saved = e.store.connections(LOCAL_WORKSPACE)?;
    let listed = saved.into_iter().filter_map(|c| {
        let model = live.iter().find(|p| p.connection && p.id == c.id)?;
        let allowed = match project.llm_policy {
            LlmPolicy::NoLlm => false,
            LlmPolicy::LocalOnly => model.local,
            LlmPolicy::AskEachTime => model.local,
            LlmPolicy::RemoteAllowed => true,
        };
        (allowed && caller.owns(&c.created_by)).then(|| ProjectConnection {
            model: model.model.clone(),
            local: model.local,
            id: c.id,
            label: c.label,
            provider: c.provider,
            status: c.status,
        })
    });
    Ok(Json(listed.collect()))
}
