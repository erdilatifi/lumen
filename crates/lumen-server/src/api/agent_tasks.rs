use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::events::SectionLabel;
use lumen_core::{Error, Result};
use lumen_store::{
    AgentTask, AgentTaskLimits, AgentTaskStart, AgentTaskState, LOCAL_WORKSPACE, NewAgentTask,
    Part, PartContent, Role,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::actions::QuestionView;
use super::error::{ApiError, ApiResult, Problem};
use crate::access::{Caller, Proof};
use crate::agent::CodeSpace;
use crate::agent_tasks::{self, Basis, DEFAULT_LIMITS, ENABLED, MOST_LIMITS, MOST_RUNNING};
use crate::engine::Engine;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Serialize, Deserialize, ToSchema)]
pub struct AgentSettings {
    pub enabled: bool,
}

#[derive(Serialize, ToSchema)]
pub struct AgentLimits {
    pub steps: u32,
    pub seconds: u64,
    pub tokens: u64,
}

impl From<AgentTaskLimits> for AgentLimits {
    fn from(limits: AgentTaskLimits) -> Self {
        Self {
            steps: limits.steps,
            seconds: limits.seconds,
            tokens: limits.tokens,
        }
    }
}

#[derive(Deserialize, ToSchema, Default)]
#[serde(deny_unknown_fields)]
pub struct WantedLimits {
    pub steps: Option<u32>,
    pub seconds: Option<u64>,
    pub tokens: Option<u64>,
}

impl WantedLimits {
    fn checked(self) -> Result<AgentTaskLimits> {
        fn within<T: PartialOrd + Default + Copy + std::fmt::Display>(
            wanted: Option<T>,
            usual: T,
            most: T,
            name: &str,
        ) -> Result<T> {
            let value = wanted.unwrap_or(usual);
            if value > T::default() && value <= most {
                return Ok(value);
            }
            Err(Error::Invalid(format!(
                "the limit of {name} must be between 1 and {most}"
            )))
        }
        Ok(AgentTaskLimits {
            steps: within(self.steps, DEFAULT_LIMITS.steps, MOST_LIMITS.steps, "steps")?,
            seconds: within(
                self.seconds,
                DEFAULT_LIMITS.seconds,
                MOST_LIMITS.seconds,
                "seconds",
            )?,
            tokens: within(
                self.tokens,
                DEFAULT_LIMITS.tokens,
                MOST_LIMITS.tokens,
                "tokens",
            )?,
            micro_dollars: None,
        })
    }
}

#[derive(Deserialize)]
pub struct OfferQuery {
    pub connection_id: Option<String>,
    pub repository_id: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct AgentOffer {
    pub connection_id: String,
    pub model: String,
    pub local: bool,
    pub provider: String,
    pub host: Option<String>,
    pub sends: Vec<String>,
    pub price_known: bool,
    pub folder: Option<String>,
    pub repository_id: Option<String>,
    pub tools: Vec<String>,
    pub limits: AgentLimits,
    pub most_limits: AgentLimits,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StartAgentTask {
    pub request_id: String,
    pub text: String,
    pub connection_id: Option<String>,
    pub repository_id: Option<String>,
    #[serde(default)]
    pub limits: WantedLimits,
    pub shown: Option<ShownOffer>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ShownOffer {
    pub connection_id: String,
    pub model: String,
    pub host: Option<String>,
    pub folder: Option<String>,
    pub repository_id: Option<String>,
}

impl ShownOffer {
    fn still_true_of(&self, basis: &Basis) -> bool {
        self.connection_id == basis.connection
            && self.model == basis.model
            && self.host == basis.host
            && self.folder == basis.folder
            && self.repository_id.as_ref() == basis.repository.as_ref().map(|chosen| &chosen.id)
    }
}

#[derive(Serialize, ToSchema)]
pub struct AgentTaskView {
    pub id: String,
    pub conversation_id: String,
    pub question_id: String,
    pub answer_id: String,
    pub connection_id: String,
    pub model: String,
    pub folder: Option<String>,
    pub repository_id: Option<String>,
    pub state: String,
    pub ending: Option<String>,
    pub note: String,
    pub stop_requested: bool,
    pub limits: AgentLimits,
    pub steps: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub created_at: i64,
    pub ended_at: Option<i64>,
    pub checked: bool,
    pub actions: Vec<AgentAction>,
    pub waiting: Vec<AgentWaiting>,
}

#[derive(Serialize, ToSchema)]
pub struct AgentAction {
    pub id: String,
    pub tool: String,
    pub target: String,
    pub state: String,
    pub note: String,
}

#[derive(Serialize, ToSchema)]
pub struct AgentWaiting {
    pub action_id: String,
    pub tool: String,
    pub target: String,
    pub question: QuestionView,
}

fn view(e: &Engine, task: AgentTask) -> Result<AgentTaskView> {
    let of_task =
        lumen_actions::Task::new(lumen_actions::ProjectId::new(&task.project_id), &task.id);
    let records = e.store.actions_of_task(LOCAL_WORKSPACE, &of_task)?;
    let undone = e.changes.undone(&records);
    let actions = records
        .into_iter()
        .map(|record| AgentAction {
            state: if undone.contains(&record.id) {
                "undone".into()
            } else {
                record.state.as_str().into()
            },
            id: record.id,
            tool: record.tool,
            target: record.target,
            note: record.note,
        })
        .collect();
    let checked = e
        .store
        .message(LOCAL_WORKSPACE, &task.answer_id)?
        .is_some_and(|answer| {
            answer.parts.iter().any(|part| {
                matches!(
                    part,
                    Part::Known(PartContent::Section {
                        label: SectionLabel::Checked,
                        ..
                    })
                )
            })
        });
    let waiting = e
        .agent
        .pending(&of_task)
        .into_iter()
        .map(|pending| AgentWaiting {
            action_id: pending.record.id.clone(),
            tool: pending.record.tool.clone(),
            target: pending.record.target.clone(),
            question: pending.into(),
        })
        .collect();
    Ok(AgentTaskView {
        state: match task.state {
            AgentTaskState::Running => "running",
            AgentTaskState::Ended => "ended",
            AgentTaskState::Interrupted => "interrupted",
        }
        .into(),
        id: task.id,
        conversation_id: task.conversation_id,
        question_id: task.question_id,
        answer_id: task.answer_id,
        connection_id: task.connection_id,
        model: task.model,
        folder: task.folder,
        repository_id: task.repository_id,
        ending: task.ending,
        note: task.note,
        stop_requested: task.stop_requested,
        limits: task.limits.into(),
        steps: task.spent.steps,
        input_tokens: task.spent.input_tokens,
        output_tokens: task.spent.output_tokens,
        created_at: task.created_at,
        ended_at: task.ended_at,
        checked,
        actions,
        waiting,
    })
}

pub(super) fn own_task(e: &Engine, caller: &Caller, id: &str) -> ApiResult<AgentTask> {
    let missing = || ApiError::not_found(format!("agent task '{id}'"));
    let task = e
        .store
        .agent_task(LOCAL_WORKSPACE, id)?
        .filter(|task| caller.owns(&task.created_by))
        .ok_or_else(missing)?;
    e.readable_conversation(caller, &task.conversation_id)
        .map_err(|error| match error {
            Error::NotFound(_) => missing(),
            other => other.into(),
        })?;
    Ok(task)
}

#[utoipa::path(get, path = "/v1/agent/settings",
    responses((status = 200, description = "whether agent tasks can be started", body = AgentSettings)))]
pub async fn get_agent_settings(State(e): S) -> ApiResult<Json<AgentSettings>> {
    let enabled = e.store.setting(ENABLED)?.as_deref() == Some("true");
    Ok(Json(AgentSettings { enabled }))
}

#[utoipa::path(put, path = "/v1/agent/settings", request_body = AgentSettings,
    responses((status = 200, description = "the setting that now holds", body = AgentSettings),
        (status = 403, description = "not an administrator of everything, or no key or start secret came with the request", body = Problem)))]
pub async fn put_agent_settings(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Json(body): Json<AgentSettings>,
) -> ApiResult<Json<AgentSettings>> {
    caller.require_everything()?;
    proof.proven_caller()?;
    e.store
        .set_setting(ENABLED, if body.enabled { "true" } else { "false" })?;
    Ok(Json(body))
}

#[utoipa::path(get, path = "/v1/conversations/{id}/agent-offer",
    params(("id" = String, Path), ("connection_id" = Option<String>, Query),
        ("repository_id" = Option<String>, Query)),
    responses((status = 200, description = "what a task started now would use", body = AgentOffer),
        (status = 400, description = "no usable model is chosen", body = Problem),
        (status = 403, description = "agent tasks are switched off, the key is not an editor, or the policy refuses the model", body = Problem),
        (status = 404, description = "no conversation or connection this caller may use", body = Problem),
        (status = 409, description = "the project is archived", body = Problem)))]
pub async fn agent_offer(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(query): Query<OfferQuery>,
) -> ApiResult<Json<AgentOffer>> {
    let basis = Basis::of(
        &e,
        &caller,
        &id,
        query.connection_id.as_deref(),
        query.repository_id.as_deref(),
    )
    .await?;
    let mut tools: Vec<String> = basis
        .tools(&e)
        .await?
        .iter()
        .map(|tool| tool.tool().name().to_owned())
        .collect();
    if basis.repository.is_some() {
        tools.extend(CodeSpace::TOOLS.map(str::to_owned));
    }
    let described = basis.described().next().is_some();
    let sends = [
        Some("your text".to_owned()),
        described.then(|| "the project's goal and instructions".to_owned()),
        Some("what the tools read".to_owned()),
        basis.repository.as_ref().map(|chosen| {
            format!(
                "code of the repository {} and what its commands print",
                chosen.path
            )
        }),
    ];
    Ok(Json(AgentOffer {
        connection_id: basis.connection,
        model: basis.model,
        local: basis.local,
        provider: basis.provider,
        host: basis.host,
        sends: sends.into_iter().flatten().collect(),
        price_known: false,
        folder: basis.folder,
        repository_id: basis.repository.map(|chosen| chosen.id),
        tools,
        limits: DEFAULT_LIMITS.into(),
        most_limits: MOST_LIMITS.into(),
    }))
}

#[utoipa::path(post, path = "/v1/conversations/{id}/agent-tasks", params(("id" = String, Path)),
    request_body = StartAgentTask,
    responses((status = 201, description = "the task started", body = AgentTaskView),
        (status = 200, description = "this request id had already started this task", body = AgentTaskView),
        (status = 400, description = "no text, a limit out of range or no usable model", body = Problem),
        (status = 403, description = "agent tasks are switched off, the key is not an editor, no key or start secret came, or the policy refuses the model", body = Problem),
        (status = 404, description = "no conversation or connection this caller may use", body = Problem),
        (status = 409, description = "a task is already running here, too many are running, or the project is archived", body = Problem)))]
pub async fn start_agent_task(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(body): Json<StartAgentTask>,
) -> ApiResult<(StatusCode, Json<AgentTaskView>)> {
    caller.require(Role::Editor)?;
    proof.proven_caller()?;
    if body.text.trim().is_empty() || body.request_id.is_empty() {
        return Err(ApiError::bad_request(
            "a task needs a text and a request id",
        ));
    }
    let limits = body.limits.checked()?;
    let basis = Basis::of(
        &e,
        &caller,
        &id,
        body.connection_id.as_deref(),
        body.repository_id.as_deref(),
    )
    .await?;
    basis.tools(&e).await?;
    if body
        .shown
        .as_ref()
        .is_some_and(|shown| !shown.still_true_of(&basis))
    {
        return Err(Error::Conflict(
            "the model, the folder or the repository is no longer the one shown; check them and start again"
                .into(),
        )
        .into());
    }
    let new = NewAgentTask {
        conversation_id: basis.conversation.clone(),
        request_id: body.request_id,
        connection_id: basis.connection.clone(),
        model: basis.model.clone(),
        folder: basis.folder.clone(),
        repository_id: basis.repository.as_ref().map(|chosen| chosen.id.clone()),
        text: body.text,
        limits,
    };
    let (status, task) = {
        let mut stops = e.agent_stops();
        let started =
            e.store
                .start_agent_task(LOCAL_WORKSPACE, &new, &caller.principal(), MOST_RUNNING)?;
        match started {
            AgentTaskStart::Started(task) => {
                agent_tasks::start(&e, &mut stops, basis, (*task).clone(), new.text);
                (StatusCode::CREATED, *task)
            }
            AgentTaskStart::AlreadyStarted(task) => (StatusCode::OK, *task),
        }
    };
    agent_tasks::changed(&e, &task.id);
    Ok((status, Json(view(&e, task)?)))
}

#[utoipa::path(get, path = "/v1/conversations/{id}/agent-tasks", params(("id" = String, Path)),
    responses((status = 200, description = "the tasks of this conversation this caller may see, oldest first", body = Vec<AgentTaskView>),
        (status = 404, description = "no conversation this caller may use", body = Problem)))]
pub async fn list_agent_tasks(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<AgentTaskView>>> {
    let conversation = e.readable_conversation(&caller, &id)?;
    let tasks = e
        .store
        .agent_tasks_of(LOCAL_WORKSPACE, &conversation.id)?
        .into_iter()
        .filter(|task| caller.owns(&task.created_by))
        .map(|task| view(&e, task))
        .collect::<Result<_>>()?;
    Ok(Json(tasks))
}

#[utoipa::path(get, path = "/v1/agent-tasks/{id}", params(("id" = String, Path)),
    responses((status = 200, description = "the task and the questions it waits on", body = AgentTaskView),
        (status = 404, description = "no task this caller may see", body = Problem)))]
pub async fn get_agent_task(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<AgentTaskView>> {
    let task = own_task(&e, &caller, &id)?;
    Ok(Json(view(&e, task)?))
}

#[utoipa::path(post, path = "/v1/agent-tasks/{id}/stop", params(("id" = String, Path)),
    responses((status = 200, description = "the task was asked to stop, or had already ended", body = AgentTaskView),
        (status = 403, description = "the key is not an editor", body = Problem),
        (status = 404, description = "no task this caller may stop", body = Problem)))]
pub async fn stop_agent_task(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<AgentTaskView>> {
    let task = own_task(&e, &caller, &id)?;
    caller.require(Role::Editor)?;
    let mut task = e.store.request_agent_stop(LOCAL_WORKSPACE, &task.id)?;
    {
        let stops = e.agent_stops();
        match stops.get(&task.id) {
            Some(stop) => stop.press(),
            None => task = e.store.interrupt_agent_task(LOCAL_WORKSPACE, &task.id)?,
        }
    }
    agent_tasks::changed(&e, &task.id);
    Ok(Json(view(&e, task)?))
}
