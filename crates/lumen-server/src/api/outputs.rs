use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use lumen_store::{DEFAULT_PROJECT, LOCAL_WORKSPACE, MadeBy, NewVersion, Output, OutputVersion};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult, Problem};
use crate::access::Caller;
use crate::engine::Engine;
use crate::output_text::{ComparedLine, compare, csv_file, file_name, markdown_file};

pub const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Deserialize)]
pub struct ListQuery {
    pub project_id: Option<String>,
    pub conversation_id: Option<String>,
}

#[derive(Deserialize)]
pub struct CompareQuery {
    pub from: String,
    pub to: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Markdown,
    Csv,
}

#[derive(Deserialize)]
pub struct ExportQuery {
    pub format: ExportFormat,
    pub version: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct AddVersion {
    pub content: String,
    pub after: String,
}

#[derive(Serialize, ToSchema)]
pub struct OutputText {
    pub output: Output,
    pub version: OutputVersion,
    pub content: String,
}

#[derive(Serialize, ToSchema)]
pub struct Comparison {
    pub from: OutputVersion,
    pub to: OutputVersion,
    pub lines: Vec<ComparedLine>,
}

fn text_of(e: &Engine, output: &Output, version: &str) -> ApiResult<(OutputVersion, String)> {
    let missing = || ApiError::not_found(format!("version '{version}'"));
    let found = e
        .store
        .output_versions(LOCAL_WORKSPACE, &output.id)?
        .into_iter()
        .find(|v| v.id == version)
        .ok_or_else(missing)?;
    let content = e
        .store
        .output_text(LOCAL_WORKSPACE, &output.id, version)?
        .ok_or_else(missing)?;
    Ok((found, content))
}

pub fn shown(e: &Engine, output: Output, version: &str) -> ApiResult<OutputText> {
    let (version, content) = text_of(e, &output, version)?;
    Ok(OutputText {
        output,
        version,
        content,
    })
}

#[utoipa::path(get, path = "/v1/outputs",
    params(("project_id" = Option<String>, Query, description = "the default project when left out"),
        ("conversation_id" = Option<String>, Query, description = "only results made in this conversation")),
    responses((status = 200, description = "the results this caller may use, last changed first", body = Vec<Output>),
        (status = 404, description = "no project or conversation this caller may use", body = Problem)))]
pub async fn list_outputs(
    State(e): S,
    Extension(caller): C,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<Vec<Output>>> {
    let project = query.project_id.as_deref().unwrap_or(DEFAULT_PROJECT);
    let project = e.readable_project(&caller, project)?;
    let conversation = query
        .conversation_id
        .map(|id| e.readable_conversation(&caller, &id))
        .transpose()?;
    let mut outputs = e.store.outputs(
        LOCAL_WORKSPACE,
        &project.id,
        conversation.as_ref().map(|c| c.id.as_str()),
    )?;
    outputs.retain(|o| caller.owns(&o.created_by));
    Ok(Json(outputs))
}

#[utoipa::path(get, path = "/v1/outputs/{id}", params(("id" = String, Path)),
    responses((status = 200, description = "the result with its newest text", body = OutputText),
        (status = 404, description = "no result this caller may use", body = Problem)))]
pub async fn get_output(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<OutputText>> {
    let output = e.readable_output(&caller, &id)?;
    let current = output.current_version_id.clone();
    Ok(Json(shown(&e, output, &current)?))
}

#[utoipa::path(delete, path = "/v1/outputs/{id}", params(("id" = String, Path)),
    responses((status = 204, description = "the result is no longer shown"),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no result this caller may use", body = Problem)))]
pub async fn delete_output(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let output = e.writable_output(&caller, &id)?;
    e.store.delete_output(LOCAL_WORKSPACE, &output.id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/v1/outputs/{id}/versions", params(("id" = String, Path)),
    responses((status = 200, description = "every version, oldest first", body = Vec<OutputVersion>),
        (status = 404, description = "no result this caller may use", body = Problem)))]
pub async fn list_versions(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<OutputVersion>>> {
    let output = e.readable_output(&caller, &id)?;
    Ok(Json(e.store.output_versions(LOCAL_WORKSPACE, &output.id)?))
}

#[utoipa::path(post, path = "/v1/outputs/{id}/versions", params(("id" = String, Path)), request_body = AddVersion,
    responses((status = 201, description = "the text is the newest version, and every earlier version is kept", body = OutputText),
        (status = 400, description = "the text is longer than 1 MB", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no result this caller may use", body = Problem),
        (status = 409, description = "`after` is not the newest version", body = Problem)))]
pub async fn add_version(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<AddVersion>,
) -> ApiResult<(StatusCode, Json<OutputText>)> {
    let output = e.writable_output(&caller, &id)?;
    if body.content.len() > MAX_OUTPUT_BYTES {
        return Err(ApiError::bad_request("the text is longer than 1 MB"));
    }
    let new = NewVersion {
        content: body.content,
        made_by: MadeBy::User,
        after: Some(body.after),
        ..NewVersion::default()
    };
    let changed =
        e.store
            .add_output_version(LOCAL_WORKSPACE, &output.id, &new, &caller.principal())?;
    let current = changed.current_version_id.clone();
    Ok((StatusCode::CREATED, Json(shown(&e, changed, &current)?)))
}

#[utoipa::path(get, path = "/v1/outputs/{id}/versions/{version}",
    params(("id" = String, Path), ("version" = String, Path)),
    responses((status = 200, body = OutputText),
        (status = 404, description = "no result or version this caller may use", body = Problem)))]
pub async fn get_version(
    State(e): S,
    Extension(caller): C,
    Path((id, version)): Path<(String, String)>,
) -> ApiResult<Json<OutputText>> {
    let output = e.readable_output(&caller, &id)?;
    Ok(Json(shown(&e, output, &version)?))
}

#[utoipa::path(post, path = "/v1/outputs/{id}/versions/{version}/restore",
    params(("id" = String, Path), ("version" = String, Path)),
    responses((status = 200, description = "a copy of this version is the newest one, and no version is lost", body = OutputText),
        (status = 400, description = "this version is already the newest one", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no result or version this caller may use", body = Problem)))]
pub async fn restore_version(
    State(e): S,
    Extension(caller): C,
    Path((id, version)): Path<(String, String)>,
) -> ApiResult<Json<OutputText>> {
    let output = e.writable_output(&caller, &id)?;
    let changed = e.store.restore_output_version(
        LOCAL_WORKSPACE,
        &output.id,
        &version,
        &caller.principal(),
    )?;
    let current = changed.current_version_id.clone();
    Ok(Json(shown(&e, changed, &current)?))
}

#[utoipa::path(get, path = "/v1/outputs/{id}/compare",
    params(("id" = String, Path), ("from" = String, Query, description = "id of a version"), ("to" = String, Query, description = "id of a version")),
    responses((status = 200, description = "every line of both versions, marked as the same, added or removed", body = Comparison),
        (status = 404, description = "no result or version this caller may use", body = Problem)))]
pub async fn compare_versions(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(query): Query<CompareQuery>,
) -> ApiResult<Json<Comparison>> {
    let output = e.readable_output(&caller, &id)?;
    let (from, old) = text_of(&e, &output, &query.from)?;
    let (to, new) = text_of(&e, &output, &query.to)?;
    Ok(Json(Comparison {
        from,
        to,
        lines: compare(&old, &new),
    }))
}

#[utoipa::path(get, path = "/v1/outputs/{id}/export",
    params(("id" = String, Path), ("format" = ExportFormat, Query, description = "CSV is for a table or a checklist"),
        ("version" = Option<String>, Query, description = "the newest version when left out")),
    responses((status = 200, description = "the text as a file", content((String = "text/markdown"), (String = "text/csv"))),
        (status = 400, description = "this kind of result has no CSV form", body = Problem),
        (status = 404, description = "no result or version this caller may use", body = Problem)))]
pub async fn export_output(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(query): Query<ExportQuery>,
) -> ApiResult<Response> {
    let output = e.readable_output(&caller, &id)?;
    let version = query
        .version
        .as_deref()
        .unwrap_or(&output.current_version_id);
    let (version, content) = text_of(&e, &output, version)?;
    let (ending, kind, file) = match query.format {
        ExportFormat::Markdown => (
            "md",
            "text/markdown",
            markdown_file(&output, &version, &content),
        ),
        ExportFormat::Csv => (
            "csv",
            "text/csv",
            csv_file(&output, &version, &content).ok_or_else(|| {
                ApiError::bad_request("only a table or a checklist has a CSV form")
            })?,
        ),
    };
    let name = file_name(&output.title, ending);
    Ok((
        [
            (header::CONTENT_TYPE, format!("{kind}; charset=utf-8")),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        file,
    )
        .into_response())
}
