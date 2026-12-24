use crate::action::Action;
use crate::class::Class;
use crate::question::{Approval, AskedBecause, Question, Request, Scope, Task};
use std::collections::HashSet;
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllowedBecause {
    ReadsInsideProject,
    ApprovedOnce,
    AllowedForTask,
    RememberedForProject,
}

#[derive(Debug)]
pub struct Allowed {
    action: Action,
    reason: AllowedBecause,
}

impl Allowed {
    pub fn reason(&self) -> AllowedBecause {
        self.reason
    }

    pub fn into_action(self) -> Action {
        self.action
    }
}

#[derive(Debug)]
#[must_use]
pub enum Decision {
    Allowed(Allowed),
    Ask(Question),
}

#[derive(Debug, Default)]
pub struct Permissions {
    approvals: Vec<Approval>,
    read_outside_text: HashSet<Task>,
    unknown: HashSet<(Task, String, String)>,
}

impl Permissions {
    pub fn record(&mut self, approval: Approval) {
        self.approvals.push(approval);
    }

    pub fn outside_text_was_read(&mut self, task: &Task) {
        self.read_outside_text.insert(task.clone());
    }

    pub fn outcome_is_unknown(&mut self, task: &Task, tool: &str, target: &str) {
        self.unknown
            .insert((task.clone(), tool.to_owned(), target.to_owned()));
    }

    pub fn decide(&mut self, task: &Task, action: Action, now: SystemTime) -> Decision {
        let exact = Scope::exact_action(task, &action);
        if self.use_up(&exact, now) {
            return allowed(action, AllowedBecause::ApprovedOnce);
        }
        let unknown = self.unknown.contains(&(
            task.clone(),
            action.tool().name().to_owned(),
            action.target().to_string(),
        ));
        match action.class() {
            Class::ReadInside => allowed(action, AllowedBecause::ReadsInsideProject),
            Class::ReadOutside if unknown => Decision::Ask(Question::OutsideRead(Request::new(
                task,
                action,
                AskedBecause::OutcomeUnknown,
            ))),
            Class::Undoable if unknown => Decision::Ask(Question::PreviewChange(Request::new(
                task,
                action,
                AskedBecause::OutcomeUnknown,
            ))),
            Class::ReadOutside => self.decide_outside_read(task, action, &exact, now),
            Class::Undoable => self.decide_change(task, action, &exact, now),
            Class::Irreversible => {
                let otherwise = if unknown {
                    AskedBecause::OutcomeUnknown
                } else if action.tool().is_classified() {
                    AskedBecause::AlwaysAsked
                } else {
                    AskedBecause::ToolHasNoClass
                };
                let reason = self.expired_or(&[&exact], otherwise);
                Decision::Ask(Question::Irreversible(Request::new(task, action, reason)))
            }
        }
    }

    fn decide_outside_read(
        &self,
        task: &Task,
        action: Action,
        exact: &Scope,
        now: SystemTime,
    ) -> Decision {
        let for_project = Scope::project_place(task, &action);
        if self.is_live(&for_project, now) {
            return allowed(action, AllowedBecause::RememberedForProject);
        }
        let for_task = Scope::task_place(task, &action);
        let reason = if self.read_outside_text.contains(task) {
            AskedBecause::OutsideTextWasRead
        } else if self.is_live(&for_task, now) {
            return allowed(action, AllowedBecause::AllowedForTask);
        } else {
            self.expired_or(
                &[exact, &for_project, &for_task],
                AskedBecause::NotAllowedYet,
            )
        };
        Decision::Ask(Question::OutsideRead(Request::new(task, action, reason)))
    }

    fn decide_change(
        &self,
        task: &Task,
        action: Action,
        exact: &Scope,
        now: SystemTime,
    ) -> Decision {
        let for_task = Scope::task_changes(task, &action);
        if self.is_live(&for_task, now) {
            return allowed(action, AllowedBecause::AllowedForTask);
        }
        let reason = self.expired_or(&[exact, &for_task], AskedBecause::NotAllowedYet);
        Decision::Ask(Question::PreviewChange(Request::new(task, action, reason)))
    }

    fn use_up(&mut self, scope: &Scope, now: SystemTime) -> bool {
        self.approvals
            .iter()
            .position(|approval| approval.scope == *scope && approval.is_live(now))
            .map(|index| self.approvals.swap_remove(index))
            .is_some()
    }

    fn is_live(&self, scope: &Scope, now: SystemTime) -> bool {
        self.approvals
            .iter()
            .any(|approval| approval.scope == *scope && approval.is_live(now))
    }

    fn expired_or(&self, scopes: &[&Scope], otherwise: AskedBecause) -> AskedBecause {
        let gave_yes = |approval: &Approval| scopes.contains(&&approval.scope);
        if self.approvals.iter().any(gave_yes) {
            AskedBecause::AllowanceExpired
        } else {
            otherwise
        }
    }
}

fn allowed(action: Action, reason: AllowedBecause) -> Decision {
    Decision::Allowed(Allowed { action, reason })
}
