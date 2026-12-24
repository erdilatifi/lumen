use std::sync::{Mutex, PoisonError};

use lumen_actions::{Action, Class, Fingerprint, Task};
use lumen_core::{Error, Result, now_ms};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionState {
    Proposed,
    Waiting,
    Approved,
    Refused,
    Running,
    Done,
    Failed,
    Unknown,
}

impl ActionState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Waiting => "waiting",
            Self::Approved => "approved",
            Self::Refused => "refused",
            Self::Running => "running",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Unknown => "unknown",
        }
    }

    pub fn may_become(self, next: Self) -> bool {
        use ActionState::*;
        matches!(
            (self, next),
            (Proposed, Waiting | Approved | Refused)
                | (Waiting, Approved | Refused)
                | (Approved, Running | Refused)
                | (Running, Done | Failed | Unknown)
        )
    }

    pub fn when_interrupted(self) -> Option<Self> {
        match self {
            Self::Proposed | Self::Waiting | Self::Approved => Some(Self::Refused),
            Self::Running => Some(Self::Unknown),
            Self::Refused | Self::Done | Self::Failed | Self::Unknown => None,
        }
    }

    pub fn has_run(self) -> bool {
        matches!(
            self,
            Self::Running | Self::Done | Self::Failed | Self::Unknown
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionRecord {
    pub id: String,
    pub task: Task,
    pub tool: String,
    pub target: String,
    pub class: Class,
    pub fingerprint: Fingerprint,
    pub brings_outside_text: bool,
    pub state: ActionState,
    pub note: String,
    pub created_at: i64,
    pub updated_at: i64,
}

impl ActionRecord {
    pub fn proposed(task: &Task, action: &Action, brings_outside_text: bool) -> Self {
        let now = now_ms();
        Self {
            id: Uuid::now_v7().to_string(),
            task: task.clone(),
            tool: action.tool().name().to_owned(),
            target: action.target().to_string(),
            class: action.class(),
            fingerprint: action.fingerprint(),
            brings_outside_text,
            state: ActionState::Proposed,
            note: String::new(),
            created_at: now,
            updated_at: now,
        }
    }

    pub fn advance(&mut self, next: ActionState, note: &str) -> Result<()> {
        if !self.state.may_become(next) {
            return Err(Error::Invalid(format!(
                "action '{}' is {} and cannot become {}",
                self.id,
                self.state.as_str(),
                next.as_str()
            )));
        }
        self.state = next;
        self.note = note.to_owned();
        self.updated_at = now_ms();
        Ok(())
    }
}

pub trait Records: Send + Sync {
    fn add(&self, record: &ActionRecord) -> Result<()>;
    fn advance(&self, id: &str, next: ActionState, note: &str) -> Result<ActionRecord>;
    fn of_task(&self, task: &Task) -> Result<Vec<ActionRecord>>;
    fn unsettled(&self) -> Result<Vec<ActionRecord>>;
}

#[derive(Debug, Default)]
pub struct InMemoryRecords(Mutex<Vec<ActionRecord>>);

impl InMemoryRecords {
    fn select(&self, wanted: impl Fn(&ActionRecord) -> bool) -> Vec<ActionRecord> {
        let records = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        records.iter().filter(|r| wanted(r)).cloned().collect()
    }
}

impl Records for InMemoryRecords {
    fn add(&self, record: &ActionRecord) -> Result<()> {
        let mut records = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if records.iter().any(|r| r.id == record.id) {
            return Err(Error::Invalid(format!(
                "action '{}' is already recorded",
                record.id
            )));
        }
        records.push(record.clone());
        Ok(())
    }

    fn advance(&self, id: &str, next: ActionState, note: &str) -> Result<ActionRecord> {
        let mut records = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let record = records
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or_else(|| Error::NotFound(format!("action '{id}'")))?;
        record.advance(next, note)?;
        Ok(record.clone())
    }

    fn of_task(&self, task: &Task) -> Result<Vec<ActionRecord>> {
        Ok(self.select(|r| r.task == *task))
    }

    fn unsettled(&self) -> Result<Vec<ActionRecord>> {
        Ok(self.select(|r| r.state.when_interrupted().is_some()))
    }
}

#[cfg(test)]
mod tests {
    use super::ActionState::{self, *};

    const ALL: [ActionState; 8] = [
        Proposed, Waiting, Approved, Refused, Running, Done, Failed, Unknown,
    ];

    #[test]
    fn an_action_runs_only_after_approval_and_an_end_is_final() {
        for state in ALL {
            assert_eq!(state.may_become(Running), state == Approved, "{state:?}");
            for end in [Done, Failed, Unknown] {
                assert_eq!(state.may_become(end), state == Running, "{state:?} {end:?}");
                assert!(!end.may_become(state), "{end:?} {state:?}");
            }
            assert!(!Refused.may_become(state), "{state:?}");
        }
    }

    #[test]
    fn an_interrupted_state_moves_to_an_end_it_can_reach() {
        for state in ALL {
            match state.when_interrupted() {
                Some(end) => {
                    assert!(state.may_become(end), "{state:?}");
                    assert_eq!(end.when_interrupted(), None);
                }
                None => assert!(ALL.into_iter().all(|next| !state.may_become(next))),
            }
        }
        assert_eq!(Running.when_interrupted(), Some(Unknown));
    }
}
