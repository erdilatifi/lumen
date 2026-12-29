use lumen_actions::{Action, Class, KeyedHash, ProjectId, QUESTION_LIFETIME, RecordKey, Task};
use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::meta::{Store, collect, db};
use crate::new_id;
use crate::workspace::{need_open_project, need_project};

const ACTION_SQL: &str = "SELECT id, project_id, task_id, tool, target, class, keyed_hash, brings_outside_text, state,
    note, created_by, created_at, updated_at, expires_at, decided_by, decided_at, started_at, ended_at
    FROM actions WHERE workspace_id = ?1";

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
    const ALL: [Self; 8] = [
        Self::Proposed,
        Self::Waiting,
        Self::Approved,
        Self::Refused,
        Self::Running,
        Self::Done,
        Self::Failed,
        Self::Unknown,
    ];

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

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|state| state.as_str() == s)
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
    pub keyed_hash: Option<KeyedHash>,
    pub brings_outside_text: bool,
    pub state: ActionState,
    pub note: String,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub expires_at: Option<i64>,
    pub decided_by: Option<String>,
    pub decided_at: Option<i64>,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
}

impl ActionRecord {
    pub fn is_expired(&self, now: i64) -> bool {
        let lifetime = QUESTION_LIFETIME.as_millis() as i64;
        self.expires_at
            .is_some_and(|end| !(end - lifetime..end).contains(&now))
    }

    fn advance(&mut self, next: ActionState, by: Option<&str>, note: &str, now: i64) -> Result<()> {
        if !self.state.may_become(next) {
            return Err(Error::Invalid(format!(
                "action '{}' is {} and cannot become {}",
                self.id,
                self.state.as_str(),
                next.as_str()
            )));
        }
        match next {
            ActionState::Approved if self.is_expired(now) => {
                return Err(Error::Invalid(format!(
                    "the question about action '{}' has expired",
                    self.id
                )));
            }
            ActionState::Waiting => {
                self.expires_at = Some(now + QUESTION_LIFETIME.as_millis() as i64);
            }
            ActionState::Approved | ActionState::Refused => {
                if by.is_some() || self.decided_at.is_none() {
                    self.decided_by = by.map(str::to_owned);
                    self.decided_at = Some(now);
                }
            }
            ActionState::Running => self.started_at = Some(now),
            ActionState::Done | ActionState::Failed => self.ended_at = Some(now),
            ActionState::Proposed | ActionState::Unknown => {}
        }
        self.state = next;
        if !self.note.is_empty() && !note.is_empty() {
            self.note.push_str("; ");
        }
        self.note.push_str(note);
        self.updated_at = now;
        Ok(())
    }
}

fn parsed<T>(text: &str, column: usize, parse: fn(&str) -> Option<T>) -> rusqlite::Result<T> {
    parse(text).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            Box::new(Error::Storage(format!("unreadable action: '{text}'"))),
        )
    })
}

fn read_as<T>(r: &Row, column: usize, parse: fn(&str) -> Option<T>) -> rusqlite::Result<T> {
    parsed(&r.get::<_, String>(column)?, column, parse)
}

fn action_row(r: &Row) -> rusqlite::Result<ActionRecord> {
    Ok(ActionRecord {
        id: r.get(0)?,
        task: Task::new(
            ProjectId::new(r.get::<_, String>(1)?),
            r.get::<_, String>(2)?,
        ),
        tool: r.get(3)?,
        target: r.get(4)?,
        class: read_as(r, 5, Class::parse)?,
        keyed_hash: r
            .get::<_, Option<String>>(6)?
            .map(|text| parsed(&text, 6, KeyedHash::from_hex))
            .transpose()?,
        brings_outside_text: r.get(7)?,
        state: read_as(r, 8, ActionState::parse)?,
        note: r.get(9)?,
        created_by: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
        expires_at: r.get(13)?,
        decided_by: r.get(14)?,
        decided_at: r.get(15)?,
        started_at: r.get(16)?,
        ended_at: r.get(17)?,
    })
}

fn find_action(conn: &Connection, workspace: &str, id: &str) -> Result<Option<ActionRecord>> {
    conn.query_row(
        &format!("{ACTION_SQL} AND id = ?2"),
        [workspace, id],
        action_row,
    )
    .optional()
    .map_err(db)
}

fn need_action(conn: &Connection, workspace: &str, id: &str) -> Result<ActionRecord> {
    find_action(conn, workspace, id)?.ok_or_else(|| Error::NotFound(format!("action '{id}'")))
}

impl Store {
    pub fn add_action(
        &self,
        workspace: &str,
        task: &Task,
        action: &Action,
        brings_outside_text: bool,
        created_by: &str,
        key: Option<&RecordKey>,
    ) -> Result<ActionRecord> {
        let id = new_id();
        let conn = self.write();
        need_open_project(&conn, workspace, task.project().as_str())?;
        conn.execute(
            "INSERT INTO actions (id, workspace_id, project_id, task_id, tool, target, class, keyed_hash,
             brings_outside_text, state, owner_id, created_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
            params![
                id,
                workspace,
                task.project().as_str(),
                task.id(),
                action.tool().name(),
                action.target().recorded(),
                action.class().as_str(),
                key.map(|key| action.keyed_hash(key).to_string()),
                brings_outside_text,
                ActionState::Proposed.as_str(),
                self.owner,
                created_by,
                now_ms()
            ],
        )
        .map_err(db)?;
        need_action(&conn, workspace, &id)
    }

    pub fn advance_action(
        &self,
        workspace: &str,
        id: &str,
        next: ActionState,
        by: Option<&str>,
        note: &str,
    ) -> Result<ActionRecord> {
        self.advance_action_at(workspace, id, next, by, note, now_ms())
    }

    fn advance_action_at(
        &self,
        workspace: &str,
        id: &str,
        next: ActionState,
        by: Option<&str>,
        note: &str,
        now: i64,
    ) -> Result<ActionRecord> {
        let mut conn = self.write();
        let survives_power_loss = next == ActionState::Running;
        if survives_power_loss {
            conn.execute_batch("PRAGMA synchronous=FULL;").map_err(db)?;
        }
        let advanced = self.write_step(&mut conn, workspace, id, |record| {
            record.advance(next, by, note, now)
        });
        if survives_power_loss {
            conn.execute_batch("PRAGMA synchronous=NORMAL;")
                .map_err(db)?;
        }
        advanced
    }

    fn write_step(
        &self,
        conn: &mut Connection,
        workspace: &str,
        id: &str,
        step: impl FnOnce(&mut ActionRecord) -> Result<()>,
    ) -> Result<ActionRecord> {
        let tx = conn.transaction().map_err(db)?;
        let mut record = need_action(&tx, workspace, id)?;
        step(&mut record)?;
        if matches!(
            record.state,
            ActionState::Waiting | ActionState::Approved | ActionState::Running
        ) {
            need_open_project(&tx, workspace, record.task.project().as_str())?;
        }
        let written = tx
            .execute(
                "UPDATE actions SET state = ?3, note = ?4, updated_at = ?5, expires_at = ?6, decided_by = ?7,
                 decided_at = ?8, started_at = ?9, ended_at = ?10
                 WHERE workspace_id = ?1 AND id = ?2 AND owner_id = ?11",
                params![
                    workspace,
                    id,
                    record.state.as_str(),
                    record.note,
                    record.updated_at,
                    record.expires_at,
                    record.decided_by,
                    record.decided_at,
                    record.started_at,
                    record.ended_at,
                    self.owner
                ],
            )
            .map_err(db)?;
        if written == 0 {
            return Err(Error::Invalid(format!(
                "action '{id}' belongs to another process"
            )));
        }
        tx.commit().map_err(db)?;
        Ok(record)
    }

    pub fn action(&self, workspace: &str, id: &str) -> Result<Option<ActionRecord>> {
        find_action(&self.read(), workspace, id)
    }

    pub fn actions_of_task(&self, workspace: &str, task: &Task) -> Result<Vec<ActionRecord>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{ACTION_SQL} AND project_id = ?2 AND task_id = ?3 ORDER BY rowid"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map([workspace, task.project().as_str(), task.id()], action_row)
                .map_err(db)?,
        )
    }

    pub fn actions_of_project(
        &self,
        workspace: &str,
        project: &str,
        created_by: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ActionRecord>> {
        let conn = self.read();
        need_project(&conn, workspace, project)?;
        let mut stmt = conn
            .prepare(&format!(
                "{ACTION_SQL} AND project_id = ?2 AND (?3 IS NULL OR created_by = ?3)
                 AND (state = 'waiting' OR rowid IN (SELECT rowid FROM actions
                     WHERE workspace_id = ?1 AND project_id = ?2 AND (?3 IS NULL OR created_by = ?3)
                     AND state <> 'waiting' ORDER BY rowid DESC LIMIT ?4))
                 ORDER BY state <> 'waiting', rowid DESC"
            ))
            .map_err(db)?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        collect(
            stmt.query_map(params![workspace, project, created_by, limit], action_row)
                .map_err(db)?,
        )
    }

    pub(crate) fn settle_actions(&self, conn: &Connection, now: i64) -> Result<usize> {
        let owners: Vec<String> = {
            let mut stmt = conn
                .prepare(
                    "SELECT DISTINCT owner_id FROM actions
                     WHERE state IN ('proposed', 'waiting', 'approved', 'running')",
                )
                .map_err(db)?;
            collect(stmt.query_map([], |r| r.get(0)).map_err(db)?)?
        };
        let mut settled = 0;
        for owner in owners {
            if owner == self.owner || self.held(&owner) {
                continue;
            }
            settled += conn
                .execute(
                    "UPDATE actions SET state = 'refused', decided_at = COALESCE(decided_at, ?2), updated_at = ?2,
                     note = note || iif(note = '', '', '; ') || 'Lumen was closed before this action started'
                     WHERE owner_id = ?1 AND state IN ('proposed', 'waiting', 'approved')",
                    params![owner, now],
                )
                .map_err(db)?;
            settled += conn
                .execute(
                    "UPDATE actions SET state = 'unknown', updated_at = ?2,
                     note = note || iif(note = '', '', '; ') ||
                     'Lumen was closed while this action was running; it may or may not have happened'
                     WHERE owner_id = ?1 AND state = 'running'",
                    params![owner, now],
                )
                .map_err(db)?;
        }
        Ok(settled)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use lumen_actions::{ProjectPath, Target, Tool};

    use super::ActionState::*;
    use super::*;
    use crate::{
        DEFAULT_PROJECT, LOCAL_WORKSPACE as HERE, NewProject, ProjectChange, ProjectStatus,
    };

    const CHILD_DATABASE: &str = "LUMEN_TEST_ACTION_DATABASE";
    const CHILD_STATE: &str = "LUMEN_TEST_ACTION_STATE";

    fn store(dir: &Path) -> Store {
        Store::open(&dir.join("lumen.db")).unwrap()
    }

    fn task() -> Task {
        Task::new(ProjectId::new(DEFAULT_PROJECT), "t")
    }

    fn write(content: &str) -> Action {
        let target = Target::Project(ProjectPath::new("a.md").unwrap());
        Action::new(
            Tool::classified("write_note", Class::Undoable),
            target,
            content,
        )
    }

    fn new_project(name: &str) -> NewProject {
        NewProject {
            name: name.into(),
            ..NewProject::default()
        }
    }

    fn key() -> RecordKey {
        RecordKey::from_secret("k")
    }

    fn add(s: &Store) -> ActionRecord {
        s.add_action(HERE, &task(), &write("x"), true, "key:7", Some(&key()))
            .unwrap()
    }

    fn path_to(state: ActionState) -> &'static [ActionState] {
        match state {
            Proposed => &[],
            Waiting => &[Waiting],
            Approved => &[Waiting, Approved],
            Refused => &[Waiting, Refused],
            Running => &[Waiting, Approved, Running],
            Done => &[Waiting, Approved, Running, Done],
            Failed => &[Waiting, Approved, Running, Failed],
            Unknown => &[Waiting, Approved, Running, Unknown],
        }
    }

    fn brought_to(s: &Store, state: ActionState) -> ActionRecord {
        path_to(state).iter().fold(add(s), |record, next| {
            let note = if *next == Approved { "yes" } else { "" };
            s.advance_action(HERE, &record.id, *next, Some("owner"), note)
                .unwrap()
        })
    }

    fn only(s: &Store) -> ActionRecord {
        let mut all = s.actions_of_task(HERE, &task()).unwrap();
        assert_eq!(all.len(), 1);
        all.remove(0)
    }

    #[test]
    fn an_action_runs_only_after_approval_and_an_end_is_final() {
        for state in ActionState::ALL {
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
        for state in ActionState::ALL {
            match state.when_interrupted() {
                Some(end) => {
                    assert!(state.may_become(end), "{state:?}");
                    assert_eq!(end.when_interrupted(), None);
                }
                None => assert!(
                    ActionState::ALL
                        .into_iter()
                        .all(|next| !state.may_become(next))
                ),
            }
        }
        assert_eq!(Running.when_interrupted(), Some(Unknown));
    }

    #[test]
    fn a_record_says_who_asked_who_decided_and_when_it_ran() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        for state in ActionState::ALL {
            let record = brought_to(&s, state);
            let stored = s.actions_of_task(HERE, &task()).unwrap();
            assert_eq!(stored.last(), Some(&record), "{state:?}");
            assert_eq!(record.state, state);
            assert_eq!(record.created_by, "key:7");
            assert_eq!(record.target, "project file a.md");
            assert_eq!(record.class, Class::Undoable);
            assert_eq!(record.keyed_hash, Some(write("x").keyed_hash(&key())));
            assert_ne!(record.keyed_hash, Some(write("y").keyed_hash(&key())));
            let decided = !matches!(state, Proposed | Waiting);
            assert_eq!(record.expires_at.is_some(), state != Proposed, "{state:?}");
            assert_eq!(record.decided_by.as_deref(), decided.then_some("owner"));
            assert_eq!(record.decided_at.is_some(), decided, "{state:?}");
            assert_eq!(record.started_at.is_some(), state.has_run(), "{state:?}");
            let ended = matches!(state, Done | Failed);
            assert_eq!(record.ended_at.is_some(), ended, "{state:?}");
        }
    }

    #[test]
    fn a_step_that_is_not_allowed_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let record = brought_to(&s, Done);
        for next in ActionState::ALL {
            assert!(
                s.advance_action(HERE, &record.id, next, None, "again")
                    .is_err()
            );
        }
        assert_eq!(only(&s), record);
    }

    #[test]
    fn an_approval_stays_in_the_record_whatever_follows() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let approved = brought_to(&s, Approved);
        let cut_off = s
            .advance_action(HERE, &approved.id, Refused, None, "cut off")
            .unwrap();
        assert_eq!(cut_off.decided_by.as_deref(), Some("owner"));
        assert_eq!(cut_off.decided_at, approved.decided_at);
        assert_eq!(cut_off.note, "yes; cut off");
        assert_eq!(brought_to(&s, Done).note, "yes");
    }

    #[test]
    fn a_question_cannot_be_approved_outside_its_time() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let waiting = brought_to(&s, Waiting);
        let end = waiting.expires_at.unwrap();
        let lifetime = QUESTION_LIFETIME.as_millis() as i64;
        let approve = |now| s.advance_action_at(HERE, &waiting.id, Approved, None, "", now);
        for now in [end, end + 1, end - lifetime - 1] {
            assert!(matches!(approve(now), Err(Error::Invalid(_))), "{now}");
            assert_eq!(only(&s), waiting);
        }
        assert_eq!(approve(end - 1).unwrap().state, Approved);

        let late = brought_to(&s, Waiting);
        let refused = s.advance_action_at(HERE, &late.id, Refused, None, "", end + lifetime);
        assert_eq!(refused.unwrap().state, Refused);
    }

    #[test]
    fn a_live_process_keeps_its_actions_and_no_other_changes_them() {
        let dir = tempfile::tempdir().unwrap();
        let running = store(dir.path());
        let record = brought_to(&running, Running);
        let other = store(dir.path());
        other.expire_leases(now_ms() + 1_000_000).unwrap();
        assert_eq!(only(&other), record);
        assert!(
            other
                .advance_action(HERE, &record.id, Done, None, "")
                .is_err()
        );
        running.expire_leases(now_ms() + 1_000_000).unwrap();
        assert_eq!(only(&running), record);

        drop(running);
        other.expire_leases(now_ms()).unwrap();
        assert_eq!(only(&other).state, Unknown);
    }

    #[test]
    fn an_archived_project_starts_nothing_and_still_records_how_its_actions_end() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let project = s
            .create_project(HERE, &new_project("Old"), "owner")
            .unwrap();
        let task = Task::new(ProjectId::new(&project.id), "t");
        let add = || s.add_action(HERE, &task, &write("x"), true, "owner", None);
        let brought = |state: ActionState| {
            path_to(state).iter().fold(add().unwrap(), |record, next| {
                s.advance_action(HERE, &record.id, *next, Some("owner"), "")
                    .unwrap()
            })
        };
        let proposed = brought(Proposed);
        let waiting = brought(Waiting);
        let approved = brought(Approved);
        let running = brought(Running);
        let archive = ProjectChange {
            status: Some(ProjectStatus::Archived),
            ..ProjectChange::default()
        };
        s.update_project(HERE, &project.id, &archive).unwrap();

        assert!(matches!(add(), Err(Error::Conflict(_))));
        for (record, next) in [
            (&proposed, Waiting),
            (&waiting, Approved),
            (&approved, Running),
        ] {
            assert!(matches!(
                s.advance_action(HERE, &record.id, next, Some("owner"), ""),
                Err(Error::Conflict(_))
            ));
        }
        for (record, next) in [(&proposed, Refused), (&running, Done)] {
            s.advance_action(HERE, &record.id, next, None, "").unwrap();
        }
    }

    #[test]
    fn a_deleted_project_leaves_no_record_of_its_actions() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let kept = add(&s);
        let project = s
            .create_project(HERE, &new_project("Gone"), "owner")
            .unwrap();
        let task = Task::new(ProjectId::new(&project.id), "t");
        let gone = s
            .add_action(HERE, &task, &write("x"), true, "owner", None)
            .unwrap();
        s.delete_project(HERE, &project.id).unwrap();

        assert!(s.actions_of_task(HERE, &task).unwrap().is_empty());
        assert!(matches!(
            s.advance_action(HERE, &gone.id, Refused, None, ""),
            Err(Error::NotFound(_))
        ));
        assert_eq!(only(&s), kept);
    }

    #[test]
    fn an_action_belongs_to_a_project_of_its_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let record = add(&s);
        assert!(matches!(
            s.add_action("far", &task(), &write("x"), true, "owner", None),
            Err(Error::NotFound(_))
        ));
        assert!(matches!(
            s.advance_action("far", &record.id, Waiting, None, ""),
            Err(Error::NotFound(_))
        ));
        assert!(s.actions_of_task("far", &task()).unwrap().is_empty());
        assert_eq!(only(&s), record);
    }

    #[test]
    fn child_that_is_stopped() {
        let (Ok(dir), Ok(state)) = (std::env::var(CHILD_DATABASE), std::env::var(CHILD_STATE))
        else {
            return;
        };
        let dir = Path::new(&dir);
        let s = store(dir);
        brought_to(&s, ActionState::parse(&state).unwrap());
        std::fs::write(dir.join("reached"), "").unwrap();
        std::thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn a_forced_stop_in_any_state_leaves_a_record_with_an_end() {
        for state in ActionState::ALL {
            let dir = tempfile::tempdir().unwrap();
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "action::tests::child_that_is_stopped"])
                .env(CHILD_DATABASE, dir.path())
                .env(CHILD_STATE, state.as_str())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            while !dir.path().join("reached").exists() {
                assert!(child.try_wait().unwrap().is_none(), "{state:?}");
                std::thread::sleep(Duration::from_millis(1));
            }
            child.kill().unwrap();
            child.wait().unwrap();

            let s = store(dir.path());
            let found = only(&s);
            assert_eq!(
                found.state,
                state.when_interrupted().unwrap_or(state),
                "{state:?}"
            );
            assert_eq!(found.ended_at.is_some(), matches!(state, Done | Failed));
            if state.when_interrupted().is_some() {
                let was_approved = matches!(state, Approved | Running);
                assert_eq!(found.decided_by.is_some(), was_approved, "{state:?}");
                let reason = if was_approved { "yes; " } else { "" };
                let expected = format!("{reason}Lumen was closed");
                assert!(found.note.starts_with(&expected), "{state:?}");
            }
            for next in ActionState::ALL {
                assert!(s.advance_action(HERE, &found.id, next, None, "").is_err());
            }
        }
    }

    #[test]
    fn the_actions_of_a_project_are_listed_newest_first_and_per_caller() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let first = add(&s).id;
        let second = add(&s).id;
        let other = s
            .add_action(HERE, &task(), &write("x"), false, "key:1", None)
            .unwrap()
            .id;
        let ids = |by: Option<&str>, limit| {
            s.actions_of_project(HERE, DEFAULT_PROJECT, by, limit)
                .unwrap()
                .into_iter()
                .map(|record| record.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(None, 10),
            [other.clone(), second.clone(), first.clone()]
        );
        assert_eq!(ids(None, 2), [other.clone(), second.clone()]);
        assert_eq!(ids(Some("key:1"), 10), std::slice::from_ref(&other));
        s.advance_action(HERE, &first, Waiting, None, "").unwrap();
        assert_eq!(ids(None, 1), [first.clone(), other.clone()]);
        assert_eq!(ids(None, 0), [first]);
        assert_eq!(ids(Some("key:1"), 10), [other]);
        let unknown = s.actions_of_project(HERE, "none", None, 10);
        assert!(matches!(unknown, Err(Error::NotFound(_))));
    }
}
