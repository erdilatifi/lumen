use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::now_ms;
use lumen_store::{LOCAL_WORKSPACE, NewSchedule, Repeats, Schedule};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiResult, Problem};
use crate::access::{Caller, Proof};
use crate::engine::Engine;
use crate::schedule::{check, first_run};

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RepeatChoice {
    Once,
    Daily,
    Weekly,
}

impl From<Repeats> for RepeatChoice {
    fn from(repeats: Repeats) -> Self {
        match repeats {
            Repeats::Once => Self::Once,
            Repeats::Daily => Self::Daily,
            Repeats::Weekly => Self::Weekly,
        }
    }
}

impl From<RepeatChoice> for Repeats {
    fn from(choice: RepeatChoice) -> Self {
        match choice {
            RepeatChoice::Once => Self::Once,
            RepeatChoice::Daily => Self::Daily,
            RepeatChoice::Weekly => Self::Weekly,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct AddSchedule {
    pub instruction: String,
    pub provider: String,
    pub repeats: RepeatChoice,
    pub time_zone: String,
    pub starts_at: i64,
    pub max_minutes: u32,
    pub max_steps: u32,
}

#[derive(Serialize, ToSchema)]
pub struct ScheduleView {
    pub id: String,
    pub project_id: String,
    pub instruction: String,
    pub provider: String,
    pub repeats: RepeatChoice,
    pub time_zone: String,
    pub starts_at: i64,
    pub max_minutes: u32,
    pub max_steps: u32,
    pub enabled: bool,
    pub next_run_at: Option<i64>,
    pub last_run_at: Option<i64>,
    pub last_note: String,
}

impl From<Schedule> for ScheduleView {
    fn from(schedule: Schedule) -> Self {
        let task = schedule.task;
        Self {
            id: schedule.id,
            project_id: schedule.project_id,
            instruction: task.instruction,
            provider: task.provider,
            repeats: task.repeats.into(),
            time_zone: task.time_zone,
            starts_at: task.starts_at,
            max_minutes: task.max_minutes,
            max_steps: task.max_steps,
            enabled: schedule.enabled,
            next_run_at: schedule.next_run_at,
            last_run_at: schedule.last_run_at,
            last_note: schedule.last_note,
        }
    }
}

fn changeable(e: &Engine, caller: &Caller, proof: Proof, id: &str) -> ApiResult<Schedule> {
    let schedule = e.store.schedule(LOCAL_WORKSPACE, id)?;
    e.writable_project(caller, &schedule.project_id)?;
    proof.proven_caller()?;
    Ok(schedule)
}

#[utoipa::path(get, path = "/v1/projects/{id}/schedules", params(("id" = String, Path)),
    responses((status = 200, description = "the scheduled tasks of this project", body = [ScheduleView]),
        (status = 404, description = "no such project", body = Problem)))]
pub async fn list_schedules(
    State(e): S,
    Extension(caller): C,
    Path(project): Path<String>,
) -> ApiResult<Json<Vec<ScheduleView>>> {
    e.readable_project(&caller, &project)?;
    let schedules = e.store.schedules(LOCAL_WORKSPACE, &project)?;
    Ok(Json(schedules.into_iter().map(Into::into).collect()))
}

#[utoipa::path(post, path = "/v1/projects/{id}/schedules", params(("id" = String, Path)),
    request_body = AddSchedule,
    responses((status = 201, description = "the task is saved and switched off", body = ScheduleView),
        (status = 400, description = "no limit, an unknown time zone or a model that is not on this computer", body = Problem),
        (status = 403, description = "the key is not an editor, or the caller has not shown who it is", body = Problem),
        (status = 404, description = "no such project", body = Problem),
        (status = 409, description = "the project is archived", body = Problem)))]
pub async fn add_schedule(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(project): Path<String>,
    Json(body): Json<AddSchedule>,
) -> ApiResult<(StatusCode, Json<ScheduleView>)> {
    e.writable_project(&caller, &project)?;
    proof.proven_caller()?;
    let task = NewSchedule {
        instruction: body.instruction,
        provider: body.provider,
        repeats: body.repeats.into(),
        time_zone: body.time_zone,
        starts_at: body.starts_at,
        max_minutes: body.max_minutes,
        max_steps: body.max_steps,
    };
    check(&e, &task)?;
    let added = e
        .store
        .add_schedule(LOCAL_WORKSPACE, &project, &task, &caller.principal())?;
    Ok((StatusCode::CREATED, Json(added.into())))
}

#[utoipa::path(post, path = "/v1/schedules/{id}/enable", params(("id" = String, Path)),
    responses((status = 200, description = "the task runs at its next time", body = ScheduleView),
        (status = 403, description = "the key is not an editor, or the caller has not shown who it is", body = Problem),
        (status = 404, description = "no such task", body = Problem),
        (status = 409, description = "the project is archived", body = Problem)))]
pub async fn enable_schedule(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
) -> ApiResult<Json<ScheduleView>> {
    let schedule = changeable(&e, &caller, proof, &id)?;
    check(&e, &schedule.task)?;
    let next = first_run(&schedule.task, now_ms())?;
    let enabled = e.store.enable_schedule(LOCAL_WORKSPACE, &id, next)?;
    Ok(Json(enabled.into()))
}

#[utoipa::path(post, path = "/v1/schedules/{id}/disable", params(("id" = String, Path)),
    responses((status = 200, description = "the task no longer runs", body = ScheduleView),
        (status = 403, description = "the key is not an editor, or the caller has not shown who it is", body = Problem),
        (status = 404, description = "no such task", body = Problem)))]
pub async fn disable_schedule(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
) -> ApiResult<Json<ScheduleView>> {
    changeable(&e, &caller, proof, &id)?;
    let disabled = e.store.disable_schedule(LOCAL_WORKSPACE, &id)?;
    Ok(Json(disabled.into()))
}

#[utoipa::path(delete, path = "/v1/schedules/{id}", params(("id" = String, Path)),
    responses((status = 204, description = "the task is removed"),
        (status = 403, description = "the key is not an editor, or the caller has not shown who it is", body = Problem),
        (status = 404, description = "no such task", body = Problem)))]
pub async fn delete_schedule(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    changeable(&e, &caller, proof, &id)?;
    e.store.delete_schedule(LOCAL_WORKSPACE, &id)?;
    Ok(StatusCode::NO_CONTENT)
}
