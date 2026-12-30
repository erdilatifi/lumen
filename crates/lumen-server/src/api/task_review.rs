use std::collections::BTreeSet;
use std::path::{Path as FilePath, PathBuf};
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::{Extension, Json};
use lumen_actions::{ProjectId, Target, Task};
use lumen_core::{Error, Result};
use lumen_store::{
    ActionState, AgentTask, AgentTaskState, CheckRun, LOCAL_WORKSPACE, RepoTask, Repository, Role,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::runtime::Handle;
use utoipa::{IntoParams, ToSchema};

use super::agent_tasks::own_task;
use super::error::{ApiResult, Problem};
use super::repositories::blocking;
use crate::access::{Caller, Proof};
use crate::agent::{Asked, Names, ProjectFolder, Refusal, current, hash_of};
use crate::engine::Engine;
use crate::repo::content;
use crate::repo::push::Remote;
use crate::repo::review::{self, ChangedFile, Kind, Side};
use crate::repo::run::Runs;
use crate::repo::worktree::{self, Author};

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

const MOST_SHOWN_LINES: usize = 5_000;
const MOST_MESSAGE_CHARS: usize = 10_000;

#[derive(Serialize, ToSchema)]
pub struct TaskChanges {
    pub task_id: String,
    pub project_id: String,
    pub branch: String,
    pub base_commit: String,
    pub main_branch: String,
    pub folder: String,
    pub content: String,
    pub running: bool,
    pub uncommitted: bool,
    pub commits: Vec<TaskCommit>,
    pub files: Vec<TaskFile>,
    pub left_out: Vec<String>,
    pub remote: Option<String>,
    pub checks: Vec<TaskCheck>,
}

#[derive(Serialize, ToSchema)]
pub struct TaskCommit {
    pub id: String,
    pub title: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileChange {
    Added,
    Deleted,
    Changed,
}

#[derive(Serialize, ToSchema)]
pub struct TaskFile {
    pub path: String,
    pub change: FileChange,
    pub added_lines: Option<usize>,
    pub removed_lines: Option<usize>,
    pub can_be_refused: bool,
}

#[derive(Serialize, ToSchema)]
pub struct TaskCheck {
    pub command: Vec<String>,
    pub passed: bool,
    pub current: bool,
    pub exit_code: Option<i32>,
    pub ended_at: Option<i64>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct WhichFile {
    pub path: String,
}

#[derive(Serialize, ToSchema)]
pub struct TaskFileParts {
    pub path: String,
    pub state: Option<String>,
    pub parts: Vec<TaskFilePart>,
    pub cut: bool,
}

#[derive(Serialize, ToSchema)]
pub struct TaskFilePart {
    pub old_start: usize,
    pub new_start: usize,
    pub lines: Vec<TaskFileLine>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LineSide {
    Both,
    Old,
    New,
}

#[derive(Serialize, ToSchema)]
pub struct TaskFileLine {
    pub side: LineSide,
    pub text: String,
    pub ends_with_newline: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RefuseChange {
    pub path: String,
    pub state: Option<String>,
    pub parts: Option<BTreeSet<usize>>,
}

#[derive(Serialize, ToSchema)]
pub struct RefusedChange {
    pub action_id: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CommitChanges {
    pub content: String,
    pub message: String,
}

#[derive(Serialize, ToSchema)]
pub struct CommittedChanges {
    pub commit: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PushChanges {
    pub commit: String,
    pub address: String,
}

#[derive(Serialize, ToSchema)]
pub struct PushedChanges {
    pub branch: String,
    pub compare_page: Option<String>,
}

impl From<ChangedFile> for TaskFile {
    fn from(file: ChangedFile) -> Self {
        Self {
            path: file.path,
            change: match file.kind {
                Kind::Added => FileChange::Added,
                Kind::Deleted => FileChange::Deleted,
                Kind::Changed => FileChange::Changed,
            },
            added_lines: file.lines.map(|lines| lines.added),
            removed_lines: file.lines.map(|lines| lines.removed),
            can_be_refused: file.plain,
        }
    }
}

fn check(run: &CheckRun, now: &str) -> TaskCheck {
    TaskCheck {
        command: run.argv.clone(),
        passed: run.passed_for(&run.content_before),
        current: run.content_before == now,
        exit_code: run.exit_code,
        ended_at: run.ended_at,
    }
}

struct Review {
    task: Task,
    running: bool,
    repository: Repository,
    branch: String,
    base: String,
    folder: ProjectFolder,
}

impl Review {
    fn of(e: &Engine, task: &AgentTask) -> Result<Self> {
        let missing = || Error::NotFound(format!("working copy of task '{}'", task.id));
        let RepoTask {
            repository_id,
            branch,
            base_commit,
            ..
        } = e
            .store
            .repo_task(LOCAL_WORKSPACE, &task.id)?
            .ok_or_else(missing)?;
        let path = e.worktrees(&task.project_id)?.open(&task.id)?;
        Ok(Self {
            task: Task::new(ProjectId::new(&task.project_id), &task.id),
            running: task.state == AgentTaskState::Running,
            repository: e.store.repository(LOCAL_WORKSPACE, &repository_id)?,
            branch: branch.ok_or_else(missing)?,
            base: base_commit.ok_or_else(missing)?,
            folder: ProjectFolder::open(&path, &[])?.with_names(Names::NotGit),
        })
    }

    fn dir(&self) -> &FilePath {
        self.folder.root()
    }

    fn at_rest(&self) -> Result<()> {
        match self.running {
            true => Err(Error::Conflict(
                "the task is still running, stop it first".into(),
            )),
            false => Ok(()),
        }
    }

    fn written(&self, e: &Engine) -> Result<BTreeSet<String>> {
        e.changes.written(&self.task, self.dir())
    }

    fn content(&self, e: &Engine) -> Result<String> {
        content::fingerprint(self.dir(), self.written(e)?)
    }

    fn file(&self, path: &str) -> Result<ChangedFile> {
        review::changed_files(self.dir(), &self.base)?
            .into_iter()
            .find(|file| file.path == path)
            .ok_or_else(|| Error::NotFound(format!("change of '{path}'")))
    }

    fn now(&self, path: &str) -> Result<Option<Vec<u8>>> {
        let path = self.folder.writable(path)?;
        current(&self.folder.place(&path)?)
    }

    fn left_out(&self, e: &Engine, files: &[ChangedFile]) -> Result<Vec<String>> {
        let mut left_out = Vec::new();
        for path in self.written(e)? {
            if files.iter().all(|file| file.path != path)
                && self.dir().join(&path).is_file()
                && !worktree::is_tracked(self.dir(), &path)?
            {
                left_out.push(path);
            }
        }
        Ok(left_out)
    }

    fn checks(&self, e: &Engine, now: &str) -> Result<Vec<TaskCheck>> {
        let mut runs = e.store.check_runs(LOCAL_WORKSPACE, self.task.id())?;
        runs.reverse();
        let mut seen = BTreeSet::new();
        Ok(runs
            .iter()
            .filter(|run| seen.insert(run.argv.clone()))
            .map(|run| check(run, now))
            .collect())
    }

    fn changes(self, e: &Engine) -> Result<TaskChanges> {
        let content = self.content(e)?;
        let files = review::changed_files(self.dir(), &self.base)?;
        Ok(TaskChanges {
            checks: self.checks(e, &content)?,
            uncommitted: !content::changed(self.dir(), "HEAD")?.is_empty(),
            commits: worktree::commits(self.dir(), &self.base)?
                .into_iter()
                .map(|commit| TaskCommit {
                    id: commit.id,
                    title: commit.title,
                })
                .collect(),
            left_out: self.left_out(e, &files)?,
            remote: self.remote()?.map(|remote| remote.shown),
            files: files.into_iter().map(TaskFile::from).collect(),
            folder: self.dir().display().to_string(),
            task_id: self.task.id().to_owned(),
            project_id: self.repository.project_id.clone(),
            running: self.running,
            branch: self.branch,
            base_commit: self.base,
            main_branch: self.repository.main_branch,
            content,
        })
    }

    fn parts(&self, path: &str) -> Result<TaskFileParts> {
        let file = self.file(path)?;
        let now = if file.plain { self.now(path)? } else { None };
        let parts = review::parts(
            self.dir(),
            &self.base,
            &file,
            now.as_deref().unwrap_or_default(),
        )?;
        let mut left = MOST_SHOWN_LINES;
        let mut cut = false;
        let parts = parts
            .into_iter()
            .map(|part| {
                cut |= part.lines.len() > left;
                let lines: Vec<_> = part.lines.into_iter().take(left).collect();
                left -= lines.len();
                TaskFilePart {
                    old_start: part.old.start + 1,
                    new_start: part.new.start + 1,
                    lines: lines
                        .into_iter()
                        .map(|line| TaskFileLine {
                            side: match line.side {
                                Side::Both => LineSide::Both,
                                Side::Old => LineSide::Old,
                                Side::New => LineSide::New,
                            },
                            text: line.text,
                            ends_with_newline: line.ends,
                        })
                        .collect(),
                }
            })
            .collect();
        Ok(TaskFileParts {
            path: file.path,
            state: now.as_deref().map(hash_of),
            parts,
            cut,
        })
    }

    fn refuse(&self, e: &Engine, wanted: &RefuseChange, by: &str) -> Result<RefusedChange> {
        self.at_rest()?;
        let RefuseChange { path, state, parts } = wanted;
        let file = self.file(path)?;
        if !file.plain {
            return Err(Error::Invalid(format!(
                "'{path}' is not a plain file and cannot be refused here"
            )));
        }
        let now = self.now(path)?;
        if now.as_deref().map(hash_of) != *state {
            return Err(Error::Conflict(
                "the file changed since it was shown, look at it again".into(),
            ));
        }
        let old = match file.kind {
            Kind::Added => None,
            _ => Some(review::before(self.dir(), &self.base, path)?),
        };
        let after = match (parts, &now, &old) {
            (Some(refused), Some(now), Some(old)) => {
                let parts = review::parts(self.dir(), &self.base, &file, now)?;
                Some(review::without(old, now, &parts, refused)?)
            }
            (Some(_), ..) => {
                return Err(Error::Invalid(
                    "a new or deleted file can only be refused as a whole".into(),
                ));
            }
            (None, ..) => old,
        };
        if after == now {
            return Err(Error::Invalid(
                "only the rights of this file changed, there is no text to refuse".into(),
            ));
        }
        let refusal = Refusal {
            path,
            now: now.as_deref(),
            after: after.as_deref(),
        };
        let record = e.agent.refuse(&self.task, &self.folder, refusal, by)?;
        match record.state {
            ActionState::Done => Ok(RefusedChange {
                action_id: record.id,
            }),
            _ => Err(Error::Conflict(record.note)),
        }
    }

    fn commit(&self, e: &Engine, wanted: &CommitChanges, by: &str) -> Result<CommittedChanges> {
        self.at_rest()?;
        let message = wanted.message.trim();
        if message.is_empty() || message.chars().count() > MOST_MESSAGE_CHARS {
            return Err(Error::Invalid(format!(
                "a commit needs a message of 1 to {MOST_MESSAGE_CHARS} characters"
            )));
        }
        let author = Author::of(&PathBuf::from(&self.repository.path))?;
        let worktrees = e.worktrees(&self.repository.project_id)?;
        let asked = Asked {
            tool: "commit_changes",
            target: Target::ProjectItem {
                kind: "branch".into(),
                id: self.branch.clone(),
            },
            what: json!({"message": message}),
        };
        let commit = e.agent.asked_by_user(&self.task, asked, by, || {
            worktrees.commit(self.task.id(), &author, message, |_| {
                Ok(self.content(e)? == wanted.content)
            })
        })?;
        Ok(CommittedChanges { commit })
    }

    fn remote(&self) -> Result<Option<Remote>> {
        Remote::of(FilePath::new(&self.repository.path))
    }

    fn push(&self, e: &Engine, wanted: &PushChanges, by: &str) -> Result<PushedChanges> {
        self.at_rest()?;
        let remote = self
            .remote()?
            .filter(|remote| remote.shown == wanted.address)
            .ok_or_else(|| {
                Error::Conflict("the remote of this repository changed, look at it again".into())
            })?;
        let commits = worktree::commits(self.dir(), &self.base)?;
        if commits.first().is_none_or(|last| last.id != wanted.commit) {
            return Err(Error::Conflict(
                "this is not the newest commit of the task, look at it again".into(),
            ));
        }
        let asked = Asked {
            tool: "push_changes",
            target: Target::Service {
                name: "git".into(),
                address: remote.shown.clone(),
            },
            what: json!({"commit": wanted.commit, "branch": self.branch}),
        };
        let runs = Runs::new(e.config.data_dir.join("runs"));
        e.agent.asked_by_user(&self.task, asked, by, || {
            let push = remote.receive(&runs, self.dir(), &wanted.commit, &self.branch);
            Handle::current().block_on(push)
        })?;
        Ok(PushedChanges {
            branch: self.branch.clone(),
            compare_page: remote.compare_page(&self.repository.main_branch, &self.branch),
        })
    }
}

async fn reviewed<T: Send + 'static>(
    e: Arc<Engine>,
    task: AgentTask,
    work: impl FnOnce(&Engine, Review) -> Result<T> + Send + 'static,
) -> ApiResult<Json<T>> {
    let done = blocking(move || Review::of(&e, &task).and_then(|review| work(&e, review)));
    Ok(Json(done.await??))
}

fn changeable_task(e: &Engine, caller: &Caller, proof: &Proof, id: &str) -> ApiResult<AgentTask> {
    caller.require(Role::Admin)?;
    let task = own_task(e, caller, id)?;
    e.writable_project(caller, &task.project_id)?;
    proof.proven_caller()?;
    Ok(task)
}

#[utoipa::path(get, path = "/v1/agent-tasks/{id}/changes", params(("id" = String, Path)),
    responses((status = 200, description = "what the task changed in its working copy, its commits, and the last run of each command. A run is current when it saw exactly these files; content names them", body = TaskChanges),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no such task of this caller, or its working copy is gone", body = Problem)))]
pub async fn task_changes(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<TaskChanges>> {
    caller.require(Role::Admin)?;
    let task = own_task(&e, &caller, &id)?;
    reviewed(e, task, |e, review| review.changes(e)).await
}

#[utoipa::path(get, path = "/v1/agent-tasks/{id}/changes/file",
    params(("id" = String, Path), WhichFile),
    responses((status = 200, description = "the changed parts of one file, none when it is not text; cut says that a long change is not shown to its end", body = TaskFileParts),
        (status = 403, description = "the key is not an admin", body = Problem),
        (status = 404, description = "no such task of this caller, its working copy is gone, or this file is not changed", body = Problem)))]
pub async fn task_file_changes(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Query(WhichFile { path }): Query<WhichFile>,
) -> ApiResult<Json<TaskFileParts>> {
    caller.require(Role::Admin)?;
    let task = own_task(&e, &caller, &id)?;
    reviewed(e, task, move |_, review| review.parts(&path)).await
}

#[utoipa::path(post, path = "/v1/agent-tasks/{id}/changes/refuse", params(("id" = String, Path)),
    request_body = RefuseChange,
    responses((status = 200, description = "the file, or the named parts of it, are as before the task; the action can be undone", body = RefusedChange),
        (status = 400, description = "this file has no such parts or can only be refused as a whole", body = Problem),
        (status = 403, description = "the key is not an admin, or the caller did not show who it is", body = Problem),
        (status = 404, description = "no such task of this caller, its working copy is gone, or this file is not changed", body = Problem),
        (status = 409, description = "the task is still running, the file changed since it was shown, or the project is archived", body = Problem)))]
pub async fn refuse_task_change(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(body): Json<RefuseChange>,
) -> ApiResult<Json<RefusedChange>> {
    let task = changeable_task(&e, &caller, &proof, &id)?;
    let by = caller.principal();
    reviewed(e, task, move |e, review| review.refuse(e, &body, &by)).await
}

#[utoipa::path(post, path = "/v1/agent-tasks/{id}/commit", params(("id" = String, Path)),
    request_body = CommitChanges,
    responses((status = 200, description = "the files named by content are committed on the branch of the task, never in the repository of the user", body = CommittedChanges),
        (status = 400, description = "there is nothing to commit, no message, or git does not know the name of the user", body = Problem),
        (status = 403, description = "the key is not an admin, or the caller did not show who it is", body = Problem),
        (status = 404, description = "no such task of this caller, or its working copy is gone", body = Problem),
        (status = 409, description = "the task is still running, the files changed since they were shown, or the project is archived", body = Problem)))]
pub async fn commit_task_changes(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(body): Json<CommitChanges>,
) -> ApiResult<Json<CommittedChanges>> {
    let task = changeable_task(&e, &caller, &proof, &id)?;
    let by = caller.principal();
    reviewed(e, task, move |e, review| review.commit(e, &body, &by)).await
}

#[utoipa::path(post, path = "/v1/agent-tasks/{id}/push", params(("id" = String, Path)),
    request_body = PushChanges,
    responses((status = 200, description = "the remote of the repository has this commit on the branch of the task; compare_page is where the user can open the pull request", body = PushedChanges),
        (status = 403, description = "the key is not an admin, or the caller did not show who it is", body = Problem),
        (status = 404, description = "no such task of this caller, or its working copy is gone", body = Problem),
        (status = 409, description = "the task is still running, the remote or the newest commit is not the one that was shown, or the project is archived", body = Problem),
        (status = 502, description = "the remote refused or did not answer", body = Problem)))]
pub async fn push_task_changes(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    Json(body): Json<PushChanges>,
) -> ApiResult<Json<PushedChanges>> {
    let task = changeable_task(&e, &caller, &proof, &id)?;
    let by = caller.principal();
    reviewed(e, task, move |e, review| review.push(e, &body, &by)).await
}
