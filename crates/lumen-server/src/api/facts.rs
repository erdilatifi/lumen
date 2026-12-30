use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderName, StatusCode, header};
use axum::{Extension, Json};
use lumen_core::paragraph::paragraph_range;
use lumen_core::text::CharMap;
use lumen_core::{Error, content_hash, now_ms};
use lumen_store::{
    CheckedStatement, Fact, FactChange, FactEvent, FactFilter, FactKind, FactOrigin, FactPlace,
    FactScope, FactStatus, ForgottenFacts, LOCAL_WORKSPACE, MAX_STATEMENT_CHARS, NewFact, Role,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult, Problem};
use super::projects::present;
use crate::access::Caller;
use crate::engine::Engine;
use crate::recheck::{self, Passage};
use crate::redaction::lines_with_a_secret;

const MAX_PLACE_CHARS: usize = 4_000;

const EXPORT_VERSION: u32 = 1;
const MAX_IMPORTED_LINES: usize = 500;
const EXPORT_NAME: &str = "attachment; filename=\"lumen-memory.json\"";

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListQuery {
    pub project_id: Option<String>,
    #[serde(default)]
    pub everywhere: bool,
    pub kind: Option<FactKind>,
    pub level: Option<u8>,
    pub origin: Option<FactOrigin>,
    pub status: Option<FactStatus>,
    pub q: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateFact {
    pub statement: String,
    #[serde(default)]
    pub kind: FactKind,
    pub project_id: Option<String>,
    #[serde(default)]
    pub origin: FactOrigin,
    pub valid_from: Option<i64>,
    pub expires_at: Option<i64>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CorrectFact {
    pub statement: Option<String>,
    pub kind: Option<FactKind>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub project_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>)]
    pub valid_from: Option<Option<i64>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>)]
    pub expires_at: Option<Option<i64>>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceFact {
    pub statement: String,
    pub kind: Option<FactKind>,
    pub valid_from: Option<i64>,
    pub expires_at: Option<i64>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportFacts {
    pub text: String,
    pub project_id: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LeftOutReason {
    Secret,
    TooLong,
}

#[derive(Serialize, ToSchema)]
pub struct LeftOutLine {
    pub line: usize,
    pub reason: LeftOutReason,
}

#[derive(Serialize, ToSchema)]
pub struct FactImport {
    pub added: Vec<Fact>,
    pub already_known: usize,
    pub left_out: Vec<LeftOutLine>,
}

fn without_marker(line: &str) -> &str {
    let line = line.trim();
    if let Some(rest) = ["- ", "* ", "+ ", "\u{2022} "]
        .iter()
        .find_map(|marker| line.strip_prefix(marker))
    {
        return rest.trim_start();
    }
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    match line[digits..]
        .strip_prefix(". ")
        .or_else(|| line[digits..].strip_prefix(") "))
    {
        Some(rest) if digits > 0 => rest.trim_start(),
        _ => line,
    }
}

fn exported_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim()))
        .filter(|(_, line)| !line.starts_with('#') && !line.starts_with("```"))
        .map(|(number, line)| (number, without_marker(line)))
        .filter(|(_, line)| line.chars().any(char::is_alphanumeric))
}

impl Engine {
    fn import_facts(&self, new: &ImportFacts, by: &str) -> ApiResult<FactImport> {
        let lines: Vec<(usize, &str)> = exported_lines(&new.text).collect();
        if lines.is_empty() || lines.len() > MAX_IMPORTED_LINES {
            return Err(ApiError::bad_request(format!(
                "an import needs 1 to {MAX_IMPORTED_LINES} lines of text"
            )));
        }
        let mut import = FactImport {
            added: Vec::new(),
            already_known: 0,
            left_out: Vec::new(),
        };
        let secret = lines_with_a_secret(&new.text);
        for (line, statement) in lines {
            let reason = if statement.chars().count() > MAX_STATEMENT_CHARS {
                Some(LeftOutReason::TooLong)
            } else {
                secret
                    .as_ref()
                    .is_none_or(|secret| secret.contains(&line))
                    .then_some(LeftOutReason::Secret)
            };
            if let Some(reason) = reason {
                import.left_out.push(LeftOutLine { line, reason });
                continue;
            }
            let fact = NewFact {
                project_id: new.project_id.clone(),
                statement: statement.into(),
                origin: FactOrigin::Import,
                ..NewFact::default()
            };
            match self.store.remember_fact(LOCAL_WORKSPACE, &fact, by)? {
                (fact, true) => import.added.push(fact),
                (_, false) => import.already_known += 1,
            }
        }
        Ok(import)
    }
}

#[derive(Serialize, ToSchema)]
pub struct FactExport {
    pub version: u32,
    pub exported_at: i64,
    pub facts: Vec<Fact>,
}

impl Engine {
    fn readable_facts(&self, caller: &Caller, filter: &FactFilter) -> ApiResult<Vec<Fact>> {
        let projects = self.readable_projects(caller)?;
        let mut facts = self.store.facts(LOCAL_WORKSPACE, filter)?;
        facts.retain(|fact| {
            caller.owns(&fact.created_by)
                && fact
                    .project_id
                    .as_ref()
                    .is_none_or(|id| projects.iter().any(|p| &p.id == id))
        });
        Ok(facts)
    }

    fn passage_at(&self, caller: &Caller, place: &FactPlace) -> ApiResult<(String, Passage)> {
        let missing = || Error::NotFound(format!("document '{}'", place.document_id));
        let document = self
            .store
            .document(&place.document_id)?
            .filter(|d| self.sees(caller, Some(&d.collection_id)))
            .ok_or_else(missing)?;
        let linked = self
            .store
            .linked_document(LOCAL_WORKSPACE, &document.id, place.revision)?
            .filter(|d| !d.removed && d.revision == place.revision)
            .ok_or_else(|| Error::Invalid(format!("document '{}' has changed", document.id)))?;
        let map = CharMap::new(&linked.text);
        if place.start >= place.end || place.end > map.char_len() {
            return Err(Error::Invalid(format!(
                "{}..{} is not a place in document '{}'",
                place.start, place.end, document.id
            ))
            .into());
        }
        let (from, to) = paragraph_range(
            &linked.text,
            map.to_byte(place.start),
            map.to_byte(place.end),
        );
        let (start, end) = (map.to_char(from), map.to_char(to));
        if end - start > MAX_PLACE_CHARS {
            return Err(Error::Invalid(format!(
                "the paragraph at {}..{} is longer than {MAX_PLACE_CHARS} characters",
                place.start, place.end
            ))
            .into());
        }
        let passage = Passage {
            text: linked.text[from..to].to_string(),
            document_id: document.id,
            revision: place.revision,
            start,
            end,
        };
        Ok((document.collection_id, passage))
    }

    fn readable_fact(&self, caller: &Caller, id: &str) -> ApiResult<Fact> {
        let missing = || Error::NotFound(format!("fact '{id}'"));
        let fact = self
            .store
            .fact(LOCAL_WORKSPACE, id)?
            .filter(|fact| caller.owns(&fact.created_by))
            .ok_or_else(missing)?;
        if let Some(project) = &fact.project_id {
            self.readable_project(caller, project)
                .map_err(|_| missing())?;
        }
        Ok(fact)
    }

    fn writable_fact(&self, caller: &Caller, id: &str) -> ApiResult<Fact> {
        let fact = self.readable_fact(caller, id)?;
        caller.require(Role::Editor)?;
        Ok(fact)
    }
}

#[utoipa::path(get, path = "/v1/facts",
    params(("project_id" = Option<String>, Query, description = "only facts of this project"),
        ("everywhere" = Option<bool>, Query, description = "only facts that belong to no project; not together with `project_id`"),
        ("kind" = Option<FactKind>, Query),
        ("level" = Option<u8>, Query, description = "0 observed, 1 suggested, 2 confirmed, 3 confirmed and supported by a document"),
        ("origin" = Option<FactOrigin>, Query),
        ("status" = Option<FactStatus>, Query, description = "every status when left out, also replaced facts"),
        ("q" = Option<String>, Query, description = "part of the statement, in any case")),
    responses((status = 200, description = "the facts this caller may use, last changed first", body = Vec<Fact>),
        (status = 400, description = "an unknown filter, or a value a filter cannot have", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn list_facts(
    State(e): S,
    Extension(caller): C,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<Vec<Fact>>> {
    let scope = match (query.project_id, query.everywhere) {
        (Some(_), true) => {
            return Err(ApiError::bad_request(
                "`project_id` and `everywhere` cannot be used together",
            ));
        }
        (Some(id), false) => Some(FactScope::Project(e.readable_project(&caller, &id)?.id)),
        (None, true) => Some(FactScope::Everywhere),
        (None, false) => None,
    };
    let filter = FactFilter {
        scope,
        kind: query.kind,
        level: query.level,
        origin: query.origin,
        status: query.status,
        search: query.q,
    };
    Ok(Json(e.readable_facts(&caller, &filter)?))
}

#[utoipa::path(post, path = "/v1/facts", request_body = CreateFact,
    responses((status = 201, description = "remembered; confirmed when the origin is `user`, a suggestion for every other origin", body = Fact),
        (status = 200, description = "the same statement is already there and was not changed, its level included", body = Fact),
        (status = 400, description = "the body is not JSON, the statement is empty or too long, or the dates are the wrong way round", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem),
        (status = 409, description = "the project is archived", body = Problem),
        (status = 422, description = "an unknown field, a missing one, or a value a field cannot have", body = Problem)))]
pub async fn create_fact(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<CreateFact>,
) -> ApiResult<(StatusCode, Json<Fact>)> {
    if let Some(project) = &body.project_id {
        e.readable_project(&caller, project)?;
    }
    caller.require(Role::Editor)?;
    let new = NewFact {
        project_id: body.project_id,
        kind: body.kind,
        statement: body.statement,
        origin: body.origin,
        valid_from: body.valid_from,
        expires_at: body.expires_at,
        ..NewFact::default()
    };
    let (fact, created) = e
        .store
        .remember_fact(LOCAL_WORKSPACE, &new, &caller.principal())?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(fact)))
}

#[utoipa::path(patch, path = "/v1/facts/{id}", params(("id" = String, Path)), request_body = CorrectFact,
    responses((status = 200, description = "changed in place; a new statement counts as confirmed and is no longer supported by a document", body = Fact),
        (status = 400, description = "the body is not JSON, the statement is empty or too long, or the dates are the wrong way round", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no fact or project this caller may use", body = Problem),
        (status = 409, description = "the fact was replaced or revoked, another one already says this, or the project is archived", body = Problem),
        (status = 422, description = "an unknown field, or a value a field cannot have", body = Problem)))]
pub async fn correct_fact(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<CorrectFact>,
) -> ApiResult<Json<Fact>> {
    let fact = e.writable_fact(&caller, &id)?;
    if let Some(Some(project)) = &body.project_id {
        e.readable_project(&caller, project)?;
    }
    let change = FactChange {
        project_id: body.project_id,
        kind: body.kind,
        statement: body.statement,
        valid_from: body.valid_from,
        expires_at: body.expires_at,
    };
    let by = caller.principal();
    Ok(Json(e.store.correct_fact(
        LOCAL_WORKSPACE,
        &fact.id,
        &change,
        &by,
    )?))
}

#[utoipa::path(post, path = "/v1/facts/{id}/confirm", params(("id" = String, Path)),
    responses((status = 200, description = "confirmed; a fact that was confirmed before is not changed", body = Fact),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no fact this caller may use", body = Problem),
        (status = 409, description = "the fact was replaced or revoked, or has expired", body = Problem)))]
pub async fn confirm_fact(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Fact>> {
    let fact = e.writable_fact(&caller, &id)?;
    let by = caller.principal();
    Ok(Json(e.store.confirm_fact(
        LOCAL_WORKSPACE,
        &fact.id,
        &by,
    )?))
}

#[utoipa::path(post, path = "/v1/facts/{id}/verify", params(("id" = String, Path)), request_body = FactPlace,
    responses((status = 200, description = "the fact at level 3, supported by this place; it falls back to 2 when the place changes or goes", body = Fact),
        (status = 400, description = "the body is not JSON, the place is not in the current revision of the document or its paragraph is too long, or the fact is not confirmed yet", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no fact or no document this caller may use", body = Problem),
        (status = 409, description = "the fact was replaced or revoked, or has expired, the source does not support it, no checker could check it, or either changed during the check", body = Problem),
        (status = 422, description = "an unknown field, a missing one, or a value a field cannot have", body = Problem)))]
pub async fn verify_fact(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(place): Json<FactPlace>,
) -> ApiResult<Json<Fact>> {
    let fact = e.writable_fact(&caller, &id)?;
    let fact = e.store.verifiable_fact(LOCAL_WORKSPACE, &fact.id)?;
    let (collection, passage) = e.passage_at(&caller, &place)?;
    let place = FactPlace {
        start: passage.start,
        end: passage.end,
        ..place
    };
    let checked = CheckedStatement {
        statement: fact.statement.clone(),
        text_hash: content_hash(&passage.text),
    };
    let supported = recheck::supports(&e, collection, fact.statement, passage)
        .await
        .map_err(|error| Error::Conflict(format!("no checker could check this place: {error}")))?;
    if !supported {
        return Err(Error::Conflict("the source does not support this fact".into()).into());
    }
    let readable: Vec<String> = e
        .readable_collections(&caller)?
        .into_iter()
        .map(|c| c.id)
        .collect();
    let by = caller.principal();
    Ok(Json(e.store.verify_fact(
        LOCAL_WORKSPACE,
        &fact.id,
        &place,
        &checked,
        &readable,
        &by,
    )?))
}

#[utoipa::path(get, path = "/v1/facts/{id}/history", params(("id" = String, Path)),
    responses((status = 200, description = "what happened to the fact, oldest first: each change of level with its reason", body = Vec<FactEvent>),
        (status = 404, description = "no fact this caller may use", body = Problem)))]
pub async fn fact_history(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<FactEvent>>> {
    let fact = e.readable_fact(&caller, &id)?;
    Ok(Json(e.store.fact_events(LOCAL_WORKSPACE, &fact.id)?))
}

#[utoipa::path(post, path = "/v1/facts/{id}/replace", params(("id" = String, Path)), request_body = ReplaceFact,
    responses((status = 201, description = "the new fact, in the same project; the old one stays in the history as `replaced`", body = Fact),
        (status = 400, description = "the body is not JSON, the statement is empty or too long, or the dates are the wrong way round", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no fact this caller may use", body = Problem),
        (status = 409, description = "the fact was replaced or revoked before, one already says this, or the project is archived", body = Problem),
        (status = 422, description = "an unknown field, a missing one, or a value a field cannot have", body = Problem)))]
pub async fn replace_fact(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<ReplaceFact>,
) -> ApiResult<(StatusCode, Json<Fact>)> {
    let old = e.writable_fact(&caller, &id)?;
    let new = NewFact {
        project_id: old.project_id,
        kind: body.kind.unwrap_or(old.kind),
        statement: body.statement,
        origin: FactOrigin::User,
        valid_from: body.valid_from,
        expires_at: body.expires_at,
        ..NewFact::default()
    };
    let by = caller.principal();
    let fact = e.store.replace_fact(LOCAL_WORKSPACE, &old.id, &new, &by)?;
    Ok((StatusCode::CREATED, Json(fact)))
}

#[utoipa::path(delete, path = "/v1/facts/{id}", params(("id" = String, Path)),
    responses((status = 200, description = "the fact and every earlier one it replaced are gone; `log_cleaned` is false when another program was reading the database, and the text then leaves the log file later", body = ForgottenFacts),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no fact this caller may use", body = Problem)))]
pub async fn forget_fact(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ForgottenFacts>> {
    let fact = e.writable_fact(&caller, &id)?;
    let forgotten =
        tokio::task::spawn_blocking(move || e.store.forget_fact(LOCAL_WORKSPACE, &fact.id))
            .await
            .map_err(|_| Error::Storage("forgetting stopped before it was done".into()))??;
    Ok(Json(forgotten))
}

#[utoipa::path(get, path = "/v1/facts/export",
    responses((status = 200, description = "every fact this caller may use, with its history, as a file", body = FactExport)))]
pub async fn export_facts(
    State(e): S,
    Extension(caller): C,
) -> ApiResult<([(HeaderName, &'static str); 1], Json<FactExport>)> {
    let export = FactExport {
        version: EXPORT_VERSION,
        exported_at: now_ms(),
        facts: e.readable_facts(&caller, &FactFilter::default())?,
    };
    Ok(([(header::CONTENT_DISPOSITION, EXPORT_NAME)], Json(export)))
}

#[utoipa::path(post, path = "/v1/facts/import", request_body = ImportFacts,
    responses((status = 200, description = "each line of the text is a suggestion from an import; nothing is confirmed. Lines that look like a password, key, card or ID number are left out", body = FactImport),
        (status = 400, description = "the body is not JSON, or the text has no line or too many", body = Problem),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem),
        (status = 409, description = "the project is archived", body = Problem),
        (status = 422, description = "an unknown field, or a missing one", body = Problem)))]
pub async fn import_facts(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<ImportFacts>,
) -> ApiResult<Json<FactImport>> {
    if let Some(project) = &body.project_id {
        e.readable_project(&caller, project)?;
    }
    caller.require(Role::Editor)?;
    let by = caller.principal();
    let import = tokio::task::spawn_blocking(move || e.import_facts(&body, &by))
        .await
        .map_err(|_| Error::Storage("the import stopped before it was done".into()))??;
    Ok(Json(import))
}
