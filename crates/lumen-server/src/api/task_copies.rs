use std::path::Path as FilePath;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::{Extension, Json};
use lumen_core::{Error, Result};
use lumen_store::{AgentTask, AgentTaskState, LOCAL_WORKSPACE, Role};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::error::{ApiResult, Problem};
use super::repositories::blocking;
use crate::access::{Caller, Proof};
use crate::engine::Engine;
use crate::repo::worktree::{Cleanup, Unsaved};

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Serialize, ToSchema)]
pub struct TaskCopies {
    pub copies: Vec<TaskCopy>,
    pub bytes: u64,
}

#[derive(Serialize, ToSchema)]
pub struct TaskCopy {
    pub task_id: String,
    pub branch: String,
    pub bytes: u64,
    pub running: bool,
    pub conversation_id: Option<String>,
    pub created_at: Option<i64>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemoveTaskCopy {
    #[serde(default)]
    pub with_work: bool,
}

#[derive(Default, Serialize, ToSchema)]
pub struct TaskCopyRemoval {
    pub removed: bool,
    pub changed: Vec<String>,
    pub ignored: Vec<String>,
    pub hidden: Vec<String>,
    pub commits: Vec<String>,
}

impl From<Cleanup> for TaskCopyRemoval {
    fn from(cleanup: Cleanup) -> Self {
        let Cleanup::Kept(unsaved) = cleanup else {
            return Self {
                removed: true,
                ..Self::default()
            };
        };
        let mut kept = Self::default();
        for work in unsaved {
            match work {
                Unsaved::Changed(files) => kept.changed = files,
                Unsaved::Ignored(files) => kept.ignored = files,
                Unsaved::Hidden(files) => kept.hidden = files,
                Unsaved::Commits(commits) => kept.commits = commits,
            }
        }
        kept
    }
}

fn runs(task: &AgentTask) -> bool {
    task.state == AgentTaskState::Running
}

impl Engine {
    fn task_copies(&self, project: &str) -> Result<TaskCopies> {
        let worktrees = self.worktrees(project)?;
        let mut copies = Vec::new();
        for held in worktrees.held()? {
            let task = self.store.agent_task(LOCAL_WORKSPACE, &held.task)?;
            copies.push(TaskCopy {
                task_id: held.task,
                branch: held.branch,
                bytes: held.bytes,
                running: task.as_ref().is_some_and(runs),
                created_at: task.as_ref().map(|task| task.created_at),
                conversation_id: task.map(|task| task.conversation_id),
            });
        }
        Ok(TaskCopies {
            copies,
            bytes: worktrees.bytes(),
        })
    }

    fn remove_task_copy(&self, project: &str, id: &str, with_work: bool) -> Result<Cleanup> {
        let task = self.store.agent_task(LOCAL_WORKSPACE, id)?;
        if task.as_ref().is_some_and(runs) {
            return Err(Error::Conflict(
                "the task is still running, stop it first".into(),
            ));
        }
        let worktrees = self.worktrees(project)?;
        if with_work {
            return worktrees.discard(id).map(|()| Cleanup::Removed);
        }
        let repository = task
            .and_then(|task| task.repository_id)
            .map(|id| self.store.repository(LOCAL_WORKSPACE, &id))
            .transpose()?;
        worktrees.remove(repository.as_ref().map(|r| FilePath::new(&r.path)), id)
    }
}

#[utoipa::path(get, path = "/v1/projects/{id}/task-copies", params(("id" = String, Path)),
    responses((status = 200, description = "the working copies of agent tasks that are on the disk, and the bytes of all of them with their shared history", body = TaskCopies),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn list_task_copies(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<TaskCopies>> {
    caller.require(Role::Admin)?;
    let project = e.readable_project(&caller, &id)?;
    Ok(Json(blocking(move || e.task_copies(&project.id)).await??))
}

#[utoipa::path(delete, path = "/v1/projects/{id}/task-copies/{task}",
    params(("id" = String, Path), ("task" = String, Path), RemoveTaskCopy),
    responses((status = 200, description = "removed, or kept with the work that is only in this copy; with_work=true removes that work too", body = TaskCopyRemoval),
        (status = 400, description = "the copy no longer belongs to its repository, so its work cannot be checked", body = Problem),
        (status = 403, description = "the key is not an admin, or with_work=true and the caller did not show who it is", body = Problem),
        (status = 404, description = "no such project or copy", body = Problem),
        (status = 409, description = "the task is still running, or a file is in use", body = Problem)))]
pub async fn remove_task_copy(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path((id, task)): Path<(String, String)>,
    Query(RemoveTaskCopy { with_work }): Query<RemoveTaskCopy>,
) -> ApiResult<Json<TaskCopyRemoval>> {
    caller.require(Role::Admin)?;
    if with_work {
        proof.proven_caller()?;
    }
    let project = e.readable_project(&caller, &id)?;
    let cleanup = blocking(move || e.remove_task_copy(&project.id, &task, with_work)).await??;
    Ok(Json(cleanup.into()))
}
