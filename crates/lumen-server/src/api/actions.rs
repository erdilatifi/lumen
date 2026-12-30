use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_actions::AskedBecause;
use lumen_core::{Error, now_ms};
use lumen_store::{ActionRecord, ActionState, LOCAL_WORKSPACE};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult, Problem};
use crate::access::{Caller, Proof};
use crate::agent::{Answer, Pending, Preview, Undo};
use crate::engine::Engine;

const LISTED_ACTIONS: usize = 100;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Deserialize)]
pub struct ListQuery {
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnswerChoice {
    No,
    Once,
    ForTask,
    ForProject,
}

impl From<Answer> for AnswerChoice {
    fn from(answer: Answer) -> Self {
        match answer {
            Answer::No => Self::No,
            Answer::Once => Self::Once,
            Answer::ForTask => Self::ForTask,
            Answer::ForProject => Self::ForProject,
        }
    }
}

impl From<AnswerChoice> for Answer {
    fn from(choice: AnswerChoice) -> Self {
        match choice {
            AnswerChoice::No => Self::No,
            AnswerChoice::Once => Self::Once,
            AnswerChoice::ForTask => Self::ForTask,
            AnswerChoice::ForProject => Self::ForProject,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WhyAsked {
    NotAllowedYet,
    AllowanceExpired,
    OutsideTextWasRead,
    OutcomeUnknown,
    AlwaysAsked,
    ToolHasNoClass,
    FilesChanged,
}

impl From<AskedBecause> for WhyAsked {
    fn from(reason: AskedBecause) -> Self {
        match reason {
            AskedBecause::NotAllowedYet => Self::NotAllowedYet,
            AskedBecause::AllowanceExpired => Self::AllowanceExpired,
            AskedBecause::OutsideTextWasRead => Self::OutsideTextWasRead,
            AskedBecause::OutcomeUnknown => Self::OutcomeUnknown,
            AskedBecause::AlwaysAsked => Self::AlwaysAsked,
            AskedBecause::ToolHasNoClass => Self::ToolHasNoClass,
            AskedBecause::FilesChanged => Self::FilesChanged,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Shown {
    Text { text: String },
    Bytes { size: usize, sha256: String },
}

impl From<&[u8]> for Shown {
    fn from(bytes: &[u8]) -> Self {
        match std::str::from_utf8(bytes) {
            Ok(text) => Self::Text { text: text.into() },
            Err(_) => Self::Bytes {
                size: bytes.len(),
                sha256: hex::encode(Sha256::digest(bytes)),
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct QuestionView {
    pub content: Shown,
    pub before: Option<String>,
    pub after: Option<String>,
    pub reason: WhyAsked,
    pub answers: Vec<AnswerChoice>,
    pub expired: bool,
}

impl From<Pending> for QuestionView {
    fn from(pending: Pending) -> Self {
        let expired = pending.record.is_expired(now_ms());
        let exact = || pending.action.content().into();
        let (content, before, after) = match pending.preview {
            Some(Preview::Change { before, after }) => (exact(), before, after),
            Some(Preview::Text(text)) => (Shown::Text { text }, None, None),
            None => (exact(), None, None),
        };
        Self {
            content,
            before,
            after,
            reason: pending.reason.into(),
            answers: pending.answers.into_iter().map(Into::into).collect(),
            expired,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ActionView {
    pub id: String,
    pub task_id: String,
    pub tool: String,
    pub target: String,
    pub class: String,
    pub state: String,
    pub note: String,
    pub asked_by: String,
    pub created_at: i64,
    pub decided_by: Option<String>,
    pub ended_at: Option<i64>,
    pub can_undo: bool,
    pub question: Option<QuestionView>,
}

#[derive(Deserialize, ToSchema)]
pub struct AnswerAction {
    pub answer: AnswerChoice,
}

#[derive(Deserialize, ToSchema)]
pub struct UndoAction {
    pub seen: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum UndoOutcome {
    Ended {
        action: Box<ActionView>,
    },
    ChangedSince {
        state: String,
        now: Option<Shown>,
        saved: Option<Shown>,
    },
}

fn view(e: &Engine, caller: &Caller, record: ActionRecord) -> ApiResult<ActionView> {
    let undoable = matches!(record.state, ActionState::Done | ActionState::Unknown)
        && record.created_by == caller.principal()
        && e.changes.find(&record.id)?.is_some();
    let question = (record.state == ActionState::Waiting)
        .then(|| e.agent.question(&record.id))
        .flatten()
        .map(Into::into);
    Ok(ActionView {
        task_id: record.task.id().to_owned(),
        class: record.class.as_str().to_owned(),
        state: record.state.as_str().to_owned(),
        id: record.id,
        tool: record.tool,
        target: record.target,
        note: record.note,
        asked_by: record.created_by,
        created_at: record.created_at,
        decided_by: record.decided_by,
        ended_at: record.ended_at,
        can_undo: undoable,
        question,
    })
}

fn writable_action(e: &Engine, caller: &Caller, id: &str) -> ApiResult<ActionRecord> {
    let missing = || ApiError::not_found(format!("action '{id}'"));
    let record = e
        .store
        .action(LOCAL_WORKSPACE, id)?
        .filter(|record| caller.owns(&record.created_by))
        .ok_or_else(missing)?;
    e.writable_project(caller, record.task.project().as_str())
        .map_err(|error| match error {
            Error::NotFound(_) => missing(),
            other => other.into(),
        })?;
    Ok(record)
}

#[utoipa::path(get, path = "/v1/actions",
    params(("project_id" = Option<String>, Query, description = "every project this caller may use when left out")),
    responses((status = 200, description = "every open question this caller may see, then the newest other actions", body = Vec<ActionView>),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn list_actions(
    State(e): S,
    Extension(caller): C,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<Vec<ActionView>>> {
    let projects = match query.project_id {
        Some(id) => vec![e.readable_project(&caller, &id)?],
        None => e.readable_projects(&caller)?,
    };
    let only = (!caller.sees_everything()).then(|| caller.principal());
    let mut records = Vec::new();
    for project in projects {
        records.extend(e.store.actions_of_project(
            LOCAL_WORKSPACE,
            &project.id,
            only.as_deref(),
            LISTED_ACTIONS,
        )?);
    }
    let waiting = |record: &ActionRecord| record.state == ActionState::Waiting;
    records.sort_by_key(|record| (!waiting(record), std::cmp::Reverse(record.created_at)));
    let open = records.iter().filter(|record| waiting(record)).count();
    records.truncate(open + LISTED_ACTIONS);
    let views = records
        .into_iter()
        .map(|record| view(&e, &caller, record))
        .collect::<ApiResult<_>>()?;
    Ok(Json(views))
}

#[utoipa::path(post, path = "/v1/actions/{id}/answer", params(("id" = String, Path)),
    request_body = AnswerAction,
    responses((status = 204, description = "the answer was taken"),
        (status = 400, description = "the question expired or does not offer this answer", body = Problem),
        (status = 403, description = "the key is not an editor, or a yes or an undo came without a key or the start secret", body = Problem),
        (status = 404, description = "no open question this caller may answer", body = Problem),
        (status = 409, description = "the project is archived", body = Problem)))]
pub async fn answer_action(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(body): Json<AnswerAction>,
) -> ApiResult<StatusCode> {
    writable_action(&e, &caller, &id)?;
    if !matches!(body.answer, AnswerChoice::No) {
        proof.proven_caller()?;
    }
    e.agent
        .answer(&id, body.answer.into(), &caller.principal())?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/v1/actions/{id}/undo", params(("id" = String, Path)),
    request_body = UndoAction,
    responses((status = 200, description = "the undo ran, or the file changed since and was left alone", body = UndoOutcome),
        (status = 400, description = "there is nothing to undo", body = Problem),
        (status = 403, description = "the key is not an editor, or a yes or an undo came without a key or the start secret", body = Problem),
        (status = 404, description = "no change this caller may undo", body = Problem),
        (status = 409, description = "the project is archived", body = Problem)))]
pub async fn undo_action(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(body): Json<UndoAction>,
) -> ApiResult<Json<UndoOutcome>> {
    writable_action(&e, &caller, &id)?;
    proof.proven_caller()?;
    let engine = Arc::clone(&e);
    let by = caller.principal();
    let undo =
        tokio::task::spawn_blocking(move || engine.agent.undo(&id, &by, body.seen.as_deref()))
            .await
            .map_err(|error| Error::Storage(error.to_string()))??;
    Ok(Json(match undo {
        Undo::Ended(record) => UndoOutcome::Ended {
            action: Box::new(view(&e, &caller, *record)?),
        },
        Undo::ChangedSince { state, now, saved } => UndoOutcome::ChangedSince {
            state,
            now: now.as_deref().map(Shown::from),
            saved: saved.as_deref().map(Shown::from),
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_that_is_not_text_is_never_shown_as_text() {
        let text = Shown::from("caf\u{e9}".as_bytes());
        assert_eq!(
            text,
            Shown::Text {
                text: "caf\u{e9}".into()
            }
        );
        let Shown::Bytes { size, sha256 } = Shown::from(&[b'a', 0xff][..]) else {
            panic!("bytes were shown as text");
        };
        assert_eq!((size, sha256.len()), (2, 64));
    }
}
