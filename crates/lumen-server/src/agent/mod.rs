mod access;
mod changes;
mod code_space;
mod limits;
mod model;
mod record_key;
mod run;
mod stop;
mod tool;
pub mod tools;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::SystemTime;

use changes::{Edit, NotChanged};
pub(crate) use changes::{current, hash_of};
use lumen_actions::{
    Action, Approval, AskedBecause, Class, Permissions, Question, RecordKey, Target, Task, Tool,
};
use lumen_core::{Error, Result, now_ms};
use lumen_store::{ActionRecord, ActionState, ProjectStatus, Store};
use serde_json::json;
use tokio::sync::oneshot;
use tokio::task::spawn_blocking;

use crate::secrets::Secrets;

pub use changes::Changes;
pub use code_space::CodeSpace;
pub use limits::{Limits, Price, Spend, Spent};
pub use model::{Connected, Model};
pub use run::{Ending, Event, Job, Report};
pub use stop::Stop;
pub use tool::{AgentTool, Backs, Kit, Outcome, Preview, Proposal};
pub(crate) use tools::{Names, ProjectFolder};

const NO_FILE: &str = "no file";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    No,
    Once,
    ForTask,
    ForProject,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub record: ActionRecord,
    pub action: Action,
    pub preview: Option<Preview>,
    pub reason: AskedBecause,
    pub answers: Vec<Answer>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undo {
    Ended(Box<ActionRecord>),
    ChangedSince {
        state: String,
        now: Option<Vec<u8>>,
        saved: Option<Vec<u8>>,
    },
}

pub struct Refusal<'a> {
    pub path: &'a str,
    pub now: Option<&'a [u8]>,
    pub after: Option<&'a [u8]>,
}

struct Waiting {
    pending: Pending,
    question: Question,
    reply: oneshot::Sender<Reply>,
}

struct Reply {
    approval: Option<Approval>,
    by: String,
}

pub struct Agent {
    permissions: Mutex<Permissions>,
    store: Arc<Store>,
    workspace: String,
    changes: Arc<Changes>,
    secrets: Arc<Secrets>,
    record_key: Arc<OnceLock<Option<RecordKey>>>,
    waiting: Mutex<HashMap<String, Waiting>>,
    running: Mutex<HashSet<Task>>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Agent {
    pub fn new(secrets: Arc<Secrets>, changes: Arc<Changes>) -> Self {
        Self {
            permissions: Mutex::default(),
            store: changes.store(),
            workspace: changes.workspace().to_owned(),
            changes,
            secrets,
            record_key: Arc::default(),
            waiting: Mutex::default(),
            running: Mutex::default(),
        }
    }

    pub fn pending(&self, task: &Task) -> Vec<Pending> {
        let mut pending: Vec<_> = locked(&self.waiting)
            .values()
            .filter(|waiting| waiting.pending.record.task == *task)
            .map(|waiting| waiting.pending.clone())
            .collect();
        pending.sort_by(|a, b| a.record.id.cmp(&b.record.id));
        pending
    }

    pub fn question(&self, id: &str) -> Option<Pending> {
        locked(&self.waiting)
            .get(id)
            .map(|waiting| waiting.pending.clone())
    }

    pub fn answer(&self, id: &str, answer: Answer, by: &str) -> Result<()> {
        self.answer_at(id, answer, by, now_ms())
    }

    fn answer_at(&self, id: &str, answer: Answer, by: &str, now: i64) -> Result<()> {
        let mut waiting = locked(&self.waiting);
        let gone = || Error::NotFound(format!("question about action '{id}'"));
        let offered = &waiting.get(id).ok_or_else(gone)?.pending.answers;
        if !offered.contains(&answer) {
            return Err(Error::Invalid(format!(
                "this answer is not possible for action '{id}'"
            )));
        }
        let Waiting {
            pending,
            question,
            reply,
        } = waiting.remove(id).ok_or_else(gone)?;
        if answer != Answer::No {
            if pending.record.is_expired(now) {
                return Err(Error::Invalid(format!(
                    "the question about action '{id}' has expired"
                )));
            }
            self.check_project(&pending.record.task)?;
        }
        reply
            .send(Reply {
                approval: approval(question, answer, SystemTime::now()),
                by: by.to_owned(),
            })
            .map_err(|_| gone())
    }

    pub fn undo(&self, id: &str, by: &str, seen: Option<&str>) -> Result<Undo> {
        let missing = || Error::NotFound(format!("change '{id}'"));
        let record = self
            .store
            .action(&self.workspace, id)?
            .filter(|record| record.created_by == by)
            .ok_or_else(missing)?;
        let project = record.task.project().as_str();
        if self.store.project(&self.workspace, project)?.is_none() {
            return Err(missing());
        }
        if !matches!(record.state, ActionState::Done | ActionState::Unknown) {
            return Err(Error::Invalid(format!(
                "action '{id}' is {} and has nothing to undo",
                record.state.as_str()
            )));
        }
        let change = self.changes.find(id)?.ok_or_else(missing)?;
        let folder = ProjectFolder::open(&change.root, &[])?.with_names(change.names);
        if folder.root() != change.root {
            return Err(Error::Forbidden(
                "the project folder now leads to another place".into(),
            ));
        }
        let path = folder.writable(&change.path)?;
        let now = current(&folder.place(&path)?)?;
        let now_hash = now.as_deref().map(hash_of);
        if now_hash == change.before {
            return Err(Error::Invalid(
                "the file is already as it was before this change".into(),
            ));
        }
        let saved = self.changes.saved_copy(id, &change)?;
        let state = now_hash.as_deref().unwrap_or(NO_FILE);
        if now_hash != change.after && seen != Some(state) {
            return Ok(Undo::ChangedSince {
                state: state.to_owned(),
                now,
                saved,
            });
        }
        let action = Action::new(
            Tool::classified("undo_change", Class::Undoable),
            Target::Project(path.clone()),
            json!({"undo": id, "before": now_hash, "after": change.before}).to_string(),
        );
        let edit = |id: &str| {
            let edit = Edit {
                id,
                path: &path,
                before: now_hash.as_deref(),
                after: saved.as_deref(),
                access: change.access.as_ref(),
                undoes: Some(&record.id),
            };
            self.changes.apply(&folder, edit, || true)
        };
        self.recorded(
            &record.task,
            &action,
            by,
            "the user asked for this undo",
            edit,
        )
        .map(|record| Undo::Ended(Box::new(record)))
    }

    pub fn refuse(
        &self,
        task: &Task,
        folder: &ProjectFolder,
        refusal: Refusal<'_>,
        by: &str,
    ) -> Result<ActionRecord> {
        let Refusal { path, now, after } = refusal;
        let path = folder.writable(path)?;
        let before = now.map(hash_of);
        let action = Action::new(
            Tool::classified("refuse_change", Class::Undoable),
            Target::Project(path.clone()),
            json!({"before": before, "after": after.map(hash_of)}).to_string(),
        );
        let edit = |id: &str| {
            let edit = Edit {
                id,
                path: &path,
                before: before.as_deref(),
                after,
                access: None,
                undoes: None,
            };
            self.changes.apply(folder, edit, || true)
        };
        self.recorded(task, &action, by, "the user refused this change", edit)
    }

    pub fn commit(
        &self,
        task: &Task,
        branch: &str,
        message: &str,
        by: &str,
        commit: impl FnOnce() -> Result<String>,
    ) -> Result<String> {
        let action = Action::new(
            Tool::classified("commit_changes", Class::Irreversible),
            Target::ProjectItem {
                kind: "branch".into(),
                id: branch.into(),
            },
            json!({"message": message}).to_string(),
        );
        let mut made = Err(Error::Conflict("the commit was not made".into()));
        self.recorded(task, &action, by, "the user asked for this commit", |_| {
            made = commit();
            match &made {
                Ok(_) => Ok(()),
                Err(error) => Err(NotChanged::Failed(Error::Invalid(error.to_string()))),
            }
        })?;
        made
    }

    fn recorded(
        &self,
        task: &Task,
        action: &Action,
        by: &str,
        why: &str,
        run: impl FnOnce(&str) -> std::result::Result<(), NotChanged>,
    ) -> Result<ActionRecord> {
        let key = self
            .record_key
            .get_or_init(|| find_record_key(&self.store, &self.secrets))
            .as_ref();
        let record = self
            .store
            .add_action(&self.workspace, task, action, false, by, key)?;
        let step = |next, note: &str| {
            self.store
                .advance_action(&self.workspace, &record.id, next, Some(by), note)
        };
        step(ActionState::Approved, why)?;
        step(ActionState::Running, "")?;
        match run(&record.id) {
            Ok(()) => step(ActionState::Done, ""),
            Err(NotChanged::Failed(error)) => step(ActionState::Failed, &error.to_string()),
            Err(NotChanged::Unknown(error)) => step(ActionState::Unknown, &error.to_string()),
        }
    }

    fn check_project(&self, task: &Task) -> Result<()> {
        let id = task.project().as_str();
        match self.store.project(&self.workspace, id)? {
            Some(project) if project.status == ProjectStatus::Active => Ok(()),
            Some(_) => Err(Error::Conflict(format!("project '{id}' is archived"))),
            None => Err(Error::NotFound(format!("project '{id}'"))),
        }
    }

    async fn record_key(&self) -> Option<&RecordKey> {
        if self.record_key.get().is_none() {
            let store = Arc::clone(&self.store);
            let secrets = Arc::clone(&self.secrets);
            let found = Arc::clone(&self.record_key);
            let finding = spawn_blocking(move || {
                found.get_or_init(|| find_record_key(&store, &secrets));
            });
            if let Err(e) = finding.await {
                tracing::warn!("this action is recorded without a hash: {e}");
            }
        }
        self.record_key.get()?.as_ref()
    }

    fn recall(&self, task: &Task) -> Result<()> {
        let records = self.store.actions_of_task(&self.workspace, task)?;
        let mut permissions = locked(&self.permissions);
        for record in records.iter().filter(|r| r.state.has_run()) {
            if matches!(record.state, ActionState::Running | ActionState::Unknown) {
                permissions.outcome_is_unknown(task, &record.tool, &record.target);
            }
            if record.brings_outside_text {
                permissions.outside_text_was_read(task);
            }
        }
        Ok(())
    }
}

fn find_record_key(store: &Store, secrets: &Secrets) -> Option<RecordKey> {
    match record_key::record_key(store, secrets) {
        Ok(Some(key)) => Some(key),
        Ok(None) => {
            tracing::warn!("actions are recorded without a hash: there is no keychain");
            None
        }
        Err(e) => {
            tracing::warn!("actions are recorded without a hash: {e}");
            None
        }
    }
}

fn reason(question: &Question) -> AskedBecause {
    match question {
        Question::OutsideRead(request) => request.reason(),
        Question::PreviewChange(request) => request.reason(),
        Question::Irreversible(request) => request.reason(),
        Question::Command(request) => request.reason(),
    }
}

fn answers(question: &Question) -> Vec<Answer> {
    let mut answers = vec![Answer::No, Answer::Once];
    let reason = reason(question);
    if reason == AskedBecause::OutcomeUnknown {
        return answers;
    }
    match question {
        Question::OutsideRead(_) => {
            if reason != AskedBecause::OutsideTextWasRead {
                answers.push(Answer::ForTask);
            }
            answers.push(Answer::ForProject);
        }
        Question::Command(_) => answers.push(Answer::ForTask),
        Question::PreviewChange(_) | Question::Irreversible(_) => {}
    }
    answers
}

fn approval(question: Question, answer: Answer, now: SystemTime) -> Option<Approval> {
    match (question, answer) {
        (_, Answer::No) => None,
        (Question::OutsideRead(request), Answer::ForTask) => Some(request.yes_for_task(now, None)),
        (Question::OutsideRead(request), Answer::ForProject) => {
            Some(request.yes_for_project(now, None))
        }
        (Question::OutsideRead(request), Answer::Once) => Some(request.yes_once(now)),
        (Question::PreviewChange(request), Answer::Once) => Some(request.yes_once(now)),
        (Question::Irreversible(request), Answer::Once) => Some(request.yes_once(now)),
        (Question::Command(request), Answer::Once) => Some(request.yes_once(now)),
        (Question::Command(request), Answer::ForTask) => Some(request.yes_for_task(now, None)),
        (
            Question::PreviewChange(_) | Question::Irreversible(_),
            Answer::ForTask | Answer::ForProject,
        )
        | (Question::Command(_), Answer::ForProject) => None,
    }
}
