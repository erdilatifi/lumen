use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_store::{
    Conversation, ConversationChange, ConversationSearch, ConversationStatus, DEFAULT_PROJECT,
    LOCAL_WORKSPACE, Message, Role,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiResult, Problem};
use crate::access::Caller;
use crate::engine::Engine;

const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 1000;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Deserialize)]
pub struct ListQuery {
    pub project_id: Option<String>,
    pub q: Option<String>,
    pub status: Option<ConversationStatus>,
    pub limit: Option<usize>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateConversation {
    pub project_id: Option<String>,
    #[serde(default)]
    pub title: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateConversation {
    pub title: Option<String>,
    pub status: Option<ConversationStatus>,
}

#[derive(Serialize, ToSchema)]
pub struct ConversationMessage {
    #[serde(flatten)]
    pub message: Message,
    pub trace_ids: Vec<String>,
}

#[utoipa::path(get, path = "/v1/conversations",
    params(("project_id" = Option<String>, Query, description = "only conversations of this project"),
        ("q" = Option<String>, Query, description = "part of the title, in any case"),
        ("status" = Option<ConversationStatus>, Query, description = "every conversation of an archived project counts as archived"),
        ("limit" = Option<usize>, Query, description = "100 by default, at most 1000")),
    responses((status = 200, description = "the conversations this caller may use, last changed first", body = Vec<Conversation>),
        (status = 400, description = "`status` or `limit` has a value it cannot have", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn list_conversations(
    State(e): S,
    Extension(caller): C,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<Vec<Conversation>>> {
    let project = query
        .project_id
        .map(|id| e.readable_project(&caller, &id))
        .transpose()?;
    let search = ConversationSearch {
        project: project.map(|p| p.id),
        status: query.status,
        title: query.q.unwrap_or_default(),
        created_by: (!caller.sees_everything()).then(|| caller.principal()),
        limit: Some(query.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT)),
    };
    Ok(Json(e.store.conversations(LOCAL_WORKSPACE, &search)?))
}

#[utoipa::path(post, path = "/v1/conversations", request_body = CreateConversation,
    responses((status = 201, description = "created in the project, or in the default project when none is named; only the owner and keys in group `*` may use the default project", body = Conversation),
        (status = 400, description = "the body is not JSON, or the title is too long", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem),
        (status = 409, description = "the project is archived", body = Problem),
        (status = 422, description = "a field is unknown or has a value it cannot have", body = Problem)))]
pub async fn create_conversation(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<CreateConversation>,
) -> ApiResult<(StatusCode, Json<Conversation>)> {
    let project = e.readable_project(
        &caller,
        body.project_id.as_deref().unwrap_or(DEFAULT_PROJECT),
    )?;
    caller.require(Role::Editor)?;
    let created = e.store.create_conversation(
        LOCAL_WORKSPACE,
        &project.id,
        &body.title,
        &caller.principal(),
    )?;
    Ok((StatusCode::CREATED, Json(created)))
}

#[utoipa::path(get, path = "/v1/conversations/{id}", params(("id" = String, Path)),
    responses((status = 200, body = Conversation),
        (status = 404, description = "no conversation this caller may use", body = Problem)))]
pub async fn get_conversation(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Conversation>> {
    Ok(Json(e.readable_conversation(&caller, &id)?))
}

#[utoipa::path(patch, path = "/v1/conversations/{id}", params(("id" = String, Path)), request_body = UpdateConversation,
    responses((status = 200, body = Conversation),
        (status = 400, description = "the body is not JSON, or the title is too long", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no conversation this caller may use", body = Problem),
        (status = 422, description = "an unknown field, or a value a field cannot have", body = Problem)))]
pub async fn update_conversation(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<UpdateConversation>,
) -> ApiResult<Json<Conversation>> {
    let conversation = e.writable_conversation(&caller, &id)?;
    let change = ConversationChange {
        title: body.title,
        status: body.status,
    };
    Ok(Json(e.store.update_conversation(
        LOCAL_WORKSPACE,
        &conversation.id,
        &change,
    )?))
}

#[utoipa::path(delete, path = "/v1/conversations/{id}", params(("id" = String, Path)),
    responses((status = 204, description = "the conversation and its messages are no longer shown"),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no conversation this caller may use", body = Problem)))]
pub async fn delete_conversation(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let conversation = e.writable_conversation(&caller, &id)?;
    e.store
        .delete_conversation(LOCAL_WORKSPACE, &conversation.id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/v1/conversations/{id}/messages", params(("id" = String, Path)),
    responses((status = 200, description = "every message in the order it was added; `parent_id` links a message to the one it follows", body = Vec<ConversationMessage>),
        (status = 404, description = "no conversation this caller may use", body = Problem)))]
pub async fn list_messages(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<ConversationMessage>>> {
    let conversation = e.readable_conversation(&caller, &id)?;
    let messages = e.store.messages(LOCAL_WORKSPACE, &conversation.id)?;
    let mut traces: HashMap<String, Vec<String>> = HashMap::new();
    for link in e
        .store
        .conversation_traces(LOCAL_WORKSPACE, &conversation.id)?
    {
        if e.sees(&caller, link.collection_id.as_deref()) {
            traces
                .entry(link.message_id)
                .or_default()
                .push(link.trace_id);
        }
    }
    Ok(Json(
        messages
            .into_iter()
            .map(|message| ConversationMessage {
                trace_ids: traces.remove(&message.id).unwrap_or_default(),
                message,
            })
            .collect(),
    ))
}
