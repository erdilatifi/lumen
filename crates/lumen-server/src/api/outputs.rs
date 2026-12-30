use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, LazyLock};

use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use lumen_core::events::SectionLabel;
use lumen_store::{
    Conversation, DEFAULT_PROJECT, LOCAL_WORKSPACE, MadeBy, MessageRole, MessageStatus, NewOutput,
    NewVersion, Output, OutputCheck, OutputKind, OutputVersion, Part, PartContent,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult, Problem};
use crate::access::Caller;
use crate::engine::Engine;
use crate::output_docx::to_docx;
use crate::output_text::{
    ComparedLine, OutputSource, compare, csv_file, file_name, markdown_file, notice, word_text,
};

pub const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[S\d+\]").expect("source marker regex"));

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
    Word,
}

#[derive(Deserialize)]
pub struct ExportQuery {
    pub format: ExportFormat,
    pub version: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct AddVersion {
    pub content: Option<String>,
    pub message_id: Option<String>,
    pub after: String,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateOutput {
    pub project_id: Option<String>,
    pub conversation_id: Option<String>,
    pub message_id: Option<String>,
    pub kind: OutputKind,
    pub title: String,
    pub content: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct PreviewAnswer {
    pub message_id: String,
}

#[derive(Serialize, ToSchema)]
pub struct Preview {
    pub after: String,
    pub lines: Vec<ComparedLine>,
}

#[derive(Serialize, ToSchema)]
pub struct OutputText {
    pub output: Output,
    pub version: OutputVersion,
    pub content: String,
    pub notice: Option<String>,
    pub sources: Vec<OutputSource>,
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

pub fn shown(e: &Engine, caller: &Caller, output: Output, version: &str) -> ApiResult<OutputText> {
    let (version, content) = text_of(e, &output, version)?;
    let sources = sources_of(e, caller, &output, &version, &content)?;
    Ok(OutputText {
        output,
        notice: notice(&version).map(str::to_owned),
        version,
        content,
        sources,
    })
}

fn sources_of(
    e: &Engine,
    caller: &Caller,
    output: &Output,
    version: &OutputVersion,
    content: &str,
) -> ApiResult<Vec<OutputSource>> {
    if !MARKER.is_match(content) {
        return Ok(Vec::new());
    }
    let mut written = HashMap::new();
    let mut newest = None;
    for earlier in e.store.output_versions(LOCAL_WORKSPACE, &output.id)? {
        if earlier.made_by == MadeBy::Model && earlier.number <= version.number {
            let text = e
                .store
                .output_text(LOCAL_WORKSPACE, &output.id, &earlier.id)?
                .unwrap_or_default();
            for line in text.lines().map(str::trim) {
                if MARKER.is_match(line) {
                    written.insert(line.to_owned(), earlier.message_id.clone());
                }
            }
            newest = Some(earlier.message_id);
        }
    }
    let Some(newest) = newest else {
        return Ok(Vec::new());
    };
    let mut cited = BTreeSet::new();
    for line in content.lines().map(str::trim) {
        if !MARKER.is_match(line) {
            continue;
        }
        let message = written.get(line).unwrap_or(&newest);
        for marker in MARKER.find_iter(line) {
            cited.insert((marker.as_str().to_owned(), message.clone()));
        }
    }
    let mut sources = BTreeSet::new();
    for (tag, message) in cited {
        let name = match &message {
            Some(message) => source_name(e, caller, message, &tag)?,
            None => None,
        };
        sources.insert(OutputSource { tag, name });
    }
    Ok(sources.into_iter().collect())
}

fn source_name(e: &Engine, caller: &Caller, message: &str, tag: &str) -> ApiResult<Option<String>> {
    let traces = match e.store.message_traces(LOCAL_WORKSPACE, message) {
        Ok(traces) => traces,
        Err(lumen_core::Error::NotFound(_)) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let wanted = tag.trim_matches(['[', ']']);
    for id in traces {
        let Some(trace) = e.store.trace(&id)? else {
            continue;
        };
        let cited = trace
            .sources
            .iter()
            .find(|s| s.tag.trim_matches(['[', ']']) == wanted);
        if let Some(source) = cited {
            let document = e.readable_document(caller, &source.document_id).ok();
            return Ok(document.map(|d| d.title));
        }
    }
    Ok(None)
}

struct Answer {
    conversation: Conversation,
    version: NewVersion,
}

fn code_of(text: &str) -> String {
    let ticks = |line: &str| line.chars().take_while(|c| *c == '`').count();
    let mut lines = text.lines();
    let mut blocks = Vec::new();
    while let Some(open) = lines.find_map(|line| Some(ticks(line.trim())).filter(|n| *n >= 3)) {
        let inside: Vec<&str> = lines
            .by_ref()
            .take_while(|line| {
                let line = line.trim();
                ticks(line) < open || ticks(line) != line.len()
            })
            .collect();
        blocks.push(inside.join("\n"));
    }
    match blocks.is_empty() {
        true => text.to_owned(),
        false => blocks.join("\n\n"),
    }
}

fn answer(e: &Engine, caller: &Caller, id: &str, kind: OutputKind) -> ApiResult<Answer> {
    let missing = || ApiError::not_found(format!("message '{id}'"));
    let message = e.store.message(LOCAL_WORKSPACE, id)?.ok_or_else(missing)?;
    let conversation = e
        .readable_conversation(caller, &message.conversation_id)
        .map_err(|_| missing())?;
    if message.role != MessageRole::Assistant || message.status != MessageStatus::Done {
        return Err(ApiError::bad_request(
            "only a finished answer of Lumen can become a result",
        ));
    }
    let project = e.readable_project(caller, &conversation.project_id)?;
    let (mut content, llm_policy) =
        crate::answer::taken_from(&e.store, &message, project.llm_policy)?
            .ok_or_else(|| ApiError::bad_request("the answer has no text"))?;
    if kind == OutputKind::Code {
        content = code_of(&content);
    }
    if content.len() > MAX_OUTPUT_BYTES {
        return Err(ApiError::bad_request("the text is longer than 1 MB"));
    }
    let partly = message.parts.iter().any(|p| {
        matches!(
            p,
            Part::Known(PartContent::Section {
                label: SectionLabel::Checked,
                ..
            })
        )
    });
    let checked = match message.answer_kind {
        Some(lumen_store::AnswerKind::Checked) => OutputCheck::Checked,
        _ if partly => OutputCheck::PartlyChecked,
        _ => OutputCheck::NotChecked,
    };
    let version = NewVersion {
        content,
        made_by: MadeBy::Model,
        message_id: Some(message.id),
        checked,
        llm_policy: Some(llm_policy),
        after: None,
    };
    Ok(Answer {
        conversation,
        version,
    })
}

#[utoipa::path(post, path = "/v1/outputs", request_body = CreateOutput,
    responses((status = 201, description = "a new result, from a finished answer or from the text given; saving the same answer twice gives the same result", body = OutputText),
        (status = 400, description = "the request names both `message_id` and `content`, another project than the answer's, or an unfinished answer", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no project, conversation or answer this caller may use", body = Problem)))]
pub async fn create_output(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<CreateOutput>,
) -> ApiResult<(StatusCode, Json<OutputText>)> {
    let mut new = NewOutput {
        kind: body.kind,
        title: body.title,
        ..NewOutput::default()
    };
    if let Some(message) = &body.message_id {
        if body.content.is_some() {
            return Err(ApiError::bad_request(
                "give `message_id` or `content`, not both",
            ));
        }
        let found = answer(&e, &caller, message, body.kind)?;
        let elsewhere = |given: &Option<String>, real: &str| {
            given.as_deref().is_some_and(|given| given != real)
        };
        if elsewhere(&body.project_id, &found.conversation.project_id)
            || elsewhere(&body.conversation_id, &found.conversation.id)
        {
            return Err(ApiError::bad_request(
                "the answer belongs to another conversation or project",
            ));
        }
        new.project_id = e
            .writable_project(&caller, &found.conversation.project_id)?
            .id;
        new.conversation_id = Some(found.conversation.id);
        new.first = found.version;
    } else {
        let project = body.project_id.as_deref().unwrap_or(DEFAULT_PROJECT);
        let project = e.writable_project(&caller, project)?;
        if let Some(id) = &body.conversation_id {
            e.readable_conversation(&caller, id)?;
        }
        let content = body.content.unwrap_or_default();
        if content.len() > MAX_OUTPUT_BYTES {
            return Err(ApiError::bad_request("the text is longer than 1 MB"));
        }
        new.project_id = project.id;
        new.conversation_id = body.conversation_id;
        new.first = NewVersion {
            content,
            llm_policy: Some(project.llm_policy),
            ..NewVersion::default()
        };
    }
    let made = e
        .store
        .create_output(LOCAL_WORKSPACE, &new, &caller.principal())?;
    let current = made.current_version_id.clone();
    Ok((
        StatusCode::CREATED,
        Json(shown(&e, &caller, made, &current)?),
    ))
}

#[utoipa::path(post, path = "/v1/outputs/{id}/preview", params(("id" = String, Path)), request_body = PreviewAnswer,
    responses((status = 200, description = "how the newest text would change if this answer became the next version; nothing is written", body = Preview),
        (status = 400, description = "the answer is unfinished or has no text", body = Problem),
        (status = 404, description = "no result or answer this caller may use", body = Problem)))]
pub async fn preview_version(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<PreviewAnswer>,
) -> ApiResult<Json<Preview>> {
    let output = e.readable_output(&caller, &id)?;
    let found = answer(&e, &caller, &body.message_id, output.kind)?;
    if found.conversation.project_id != output.project_id {
        return Err(ApiError::not_found(format!(
            "message '{}'",
            body.message_id
        )));
    }
    let after = output.current_version_id.clone();
    let (_, old) = text_of(&e, &output, &after)?;
    Ok(Json(Preview {
        after,
        lines: compare(&old, &found.version.content),
    }))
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
    Ok(Json(shown(&e, &caller, output, &current)?))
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
        (status = 400, description = "the text is longer than 1 MB, or both or neither of `content` and `message_id` are given", body = Problem),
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
    let new = match (body.content, &body.message_id) {
        (Some(content), None) => {
            if content.len() > MAX_OUTPUT_BYTES {
                return Err(ApiError::bad_request("the text is longer than 1 MB"));
            }
            NewVersion {
                content,
                made_by: MadeBy::User,
                after: Some(body.after),
                ..NewVersion::default()
            }
        }
        (None, Some(message)) => {
            let found = answer(&e, &caller, message, output.kind)?;
            NewVersion {
                after: Some(body.after),
                ..found.version
            }
        }
        _ => {
            return Err(ApiError::bad_request(
                "give either `content` or `message_id`",
            ));
        }
    };
    let changed =
        e.store
            .add_output_version(LOCAL_WORKSPACE, &output.id, &new, &caller.principal())?;
    let current = changed.current_version_id.clone();
    Ok((
        StatusCode::CREATED,
        Json(shown(&e, &caller, changed, &current)?),
    ))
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
    Ok(Json(shown(&e, &caller, output, &version)?))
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
    Ok(Json(shown(&e, &caller, changed, &current)?))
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
    responses((status = 200, description = "the text as a file, with its sources and a line saying when it is not checked", content((String = "text/markdown"), (String = "text/csv"), (String = "application/vnd.openxmlformats-officedocument.wordprocessingml.document"))),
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
    let sources = sources_of(&e, &caller, &output, &version, &content)?;
    let (ending, kind, file) = match query.format {
        ExportFormat::Markdown => (
            "md",
            "text/markdown; charset=utf-8",
            markdown_file(&output, &version, &content, &sources).into_bytes(),
        ),
        ExportFormat::Csv => (
            "csv",
            "text/csv; charset=utf-8",
            csv_file(&output, &version, &content, &sources)
                .ok_or_else(|| ApiError::bad_request("only a table or a checklist has a CSV form"))?
                .into_bytes(),
        ),
        ExportFormat::Word => (
            "docx",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            to_docx(&word_text(&output, &version, &content, &sources)),
        ),
    };
    let name = file_name(&output.title, ending);
    Ok((
        [
            (header::CONTENT_TYPE, kind.to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        file,
    )
        .into_response())
}
