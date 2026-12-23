use crate::action::Action;
use crate::class::Class;
use crate::target::Place;
use blake3::Hash;
use std::marker::PhantomData;
use std::time::{Duration, SystemTime};

pub const YES_LIFETIME: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectId(String);

impl ProjectId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Task {
    project: ProjectId,
    id: String,
}

impl Task {
    pub fn new(project: ProjectId, id: impl Into<String>) -> Self {
        Self {
            project,
            id: id.into(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    ExactAction {
        task: Task,
        class: Class,
        action: Hash,
    },
    TaskPlace {
        task: Task,
        tool: String,
        place: Place,
    },
    TaskChanges {
        task: Task,
        tool: String,
    },
    ProjectPlace {
        project: ProjectId,
        tool: String,
        place: Place,
    },
}

impl Scope {
    pub(crate) fn exact_action(task: &Task, action: &Action) -> Self {
        Scope::ExactAction {
            task: task.clone(),
            class: action.class(),
            action: action.fingerprint(),
        }
    }

    pub(crate) fn task_place(task: &Task, action: &Action) -> Self {
        Scope::TaskPlace {
            task: task.clone(),
            tool: action.tool().name().to_owned(),
            place: action.target().place(),
        }
    }

    pub(crate) fn task_changes(task: &Task, action: &Action) -> Self {
        Scope::TaskChanges {
            task: task.clone(),
            tool: action.tool().name().to_owned(),
        }
    }

    pub(crate) fn project_place(task: &Task, action: &Action) -> Self {
        Scope::ProjectPlace {
            project: task.project.clone(),
            tool: action.tool().name().to_owned(),
            place: action.target().place(),
        }
    }
}

#[derive(Debug)]
#[must_use = "an approval counts only once it is recorded"]
pub struct Approval {
    pub(crate) scope: Scope,
    from: SystemTime,
    until: Option<SystemTime>,
}

impl Approval {
    pub(crate) fn is_live(&self, now: SystemTime) -> bool {
        self.from <= now && self.until.is_none_or(|until| now < until)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskedBecause {
    NotAllowedYet,
    AllowanceExpired,
    OutsideTextWasRead,
    AlwaysAsked,
    ToolHasNoClass,
}

#[derive(Debug)]
pub enum OutsideRead {}
#[derive(Debug)]
pub enum Change {}
#[derive(Debug)]
pub enum Irreversible {}

#[derive(Debug)]
pub struct Request<Kind> {
    task: Task,
    action: Action,
    reason: AskedBecause,
    kind: PhantomData<Kind>,
}

impl<Kind> Request<Kind> {
    pub(crate) fn new(task: &Task, action: Action, reason: AskedBecause) -> Self {
        Self {
            task: task.clone(),
            action,
            reason,
            kind: PhantomData,
        }
    }

    pub fn action(&self) -> &Action {
        &self.action
    }

    pub fn reason(&self) -> AskedBecause {
        self.reason
    }

    pub fn yes_once(self, now: SystemTime) -> Approval {
        Approval {
            scope: Scope::exact_action(&self.task, &self.action),
            from: now,
            until: Some(now.checked_add(YES_LIFETIME).unwrap_or(now)),
        }
    }
}

impl Request<OutsideRead> {
    pub fn yes_for_task(self, now: SystemTime, until: Option<SystemTime>) -> Approval {
        Approval {
            scope: Scope::task_place(&self.task, &self.action),
            from: now,
            until,
        }
    }

    pub fn yes_for_project(self, now: SystemTime, until: Option<SystemTime>) -> Approval {
        Approval {
            scope: Scope::project_place(&self.task, &self.action),
            from: now,
            until,
        }
    }
}

impl Request<Change> {
    pub fn yes_for_task(self, now: SystemTime, until: Option<SystemTime>) -> Approval {
        Approval {
            scope: Scope::task_changes(&self.task, &self.action),
            from: now,
            until,
        }
    }
}

#[derive(Debug)]
pub enum Question {
    OutsideRead(Request<OutsideRead>),
    PreviewChange(Request<Change>),
    Irreversible(Request<Irreversible>),
}
