use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::meta::{Store, collect, db};
use crate::new_id;
use crate::workspace::{need_open_project, need_project};

const SCHEDULE_SQL: &str =
    "SELECT id, project_id, created_by, instruction, provider, repeats, time_zone,
    starts_at, next_run_at, max_minutes, max_steps, enabled, running_until, last_run_at, last_note
    FROM scheduled_tasks WHERE workspace_id = ?1";
const ACTIVE_PROJECT: &str =
    "EXISTS (SELECT 1 FROM projects WHERE projects.workspace_id = scheduled_tasks.workspace_id
    AND projects.id = scheduled_tasks.project_id
    AND projects.status = 'active' AND projects.deleted_at IS NULL)";
const SETTLING_MS: i64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeats {
    Once,
    Daily,
    Weekly,
}

impl Repeats {
    const ALL: [Self; 3] = [Self::Once, Self::Daily, Self::Weekly];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Once => "once",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|repeats| repeats.as_str() == s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSchedule {
    pub instruction: String,
    pub provider: String,
    pub repeats: Repeats,
    pub time_zone: String,
    pub starts_at: i64,
    pub max_minutes: u32,
    pub max_steps: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub id: String,
    pub project_id: String,
    pub created_by: String,
    pub task: NewSchedule,
    pub next_run_at: Option<i64>,
    pub enabled: bool,
    pub running_until: i64,
    pub last_run_at: Option<i64>,
    pub last_note: String,
}

fn schedule_row(r: &Row) -> rusqlite::Result<Schedule> {
    let repeats: String = r.get(5)?;
    let repeats = Repeats::parse(&repeats).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            5,
            rusqlite::types::Type::Text,
            Box::new(Error::Storage(format!("unreadable schedule: '{repeats}'"))),
        )
    })?;
    Ok(Schedule {
        id: r.get(0)?,
        project_id: r.get(1)?,
        created_by: r.get(2)?,
        task: NewSchedule {
            instruction: r.get(3)?,
            provider: r.get(4)?,
            repeats,
            time_zone: r.get(6)?,
            starts_at: r.get(7)?,
            max_minutes: r.get(9)?,
            max_steps: r.get(10)?,
        },
        next_run_at: r.get(8)?,
        enabled: r.get(11)?,
        running_until: r.get(12)?,
        last_run_at: r.get(13)?,
        last_note: r.get(14)?,
    })
}

fn need_schedule(conn: &Connection, workspace: &str, id: &str) -> Result<Schedule> {
    conn.query_row(
        &format!("{SCHEDULE_SQL} AND id = ?2"),
        [workspace, id],
        schedule_row,
    )
    .optional()
    .map_err(db)?
    .ok_or_else(|| Error::NotFound(format!("scheduled task '{id}'")))
}

impl Store {
    pub fn add_schedule(
        &self,
        workspace: &str,
        project: &str,
        task: &NewSchedule,
        created_by: &str,
    ) -> Result<Schedule> {
        let id = new_id();
        let conn = self.write();
        need_open_project(&conn, workspace, project)?;
        conn.execute(
            "INSERT INTO scheduled_tasks (id, workspace_id, project_id, owner_id, created_by, instruction,
             provider, repeats, time_zone, starts_at, max_minutes, max_steps, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
            params![
                id,
                workspace,
                project,
                self.owner,
                created_by,
                task.instruction,
                task.provider,
                task.repeats.as_str(),
                task.time_zone,
                task.starts_at,
                task.max_minutes,
                task.max_steps,
                now_ms()
            ],
        )
        .map_err(db)?;
        need_schedule(&conn, workspace, &id)
    }

    pub fn schedule(&self, workspace: &str, id: &str) -> Result<Schedule> {
        need_schedule(&self.read(), workspace, id)
    }

    pub fn schedules(&self, workspace: &str, project: &str) -> Result<Vec<Schedule>> {
        let conn = self.read();
        need_project(&conn, workspace, project)?;
        let mut statement = conn
            .prepare(&format!(
                "{SCHEDULE_SQL} AND project_id = ?2 ORDER BY created_at, id"
            ))
            .map_err(db)?;
        let rows = statement
            .query_map([workspace, project], schedule_row)
            .map_err(db)?;
        collect(rows)
    }

    pub fn enable_schedule(&self, workspace: &str, id: &str, next_run_at: i64) -> Result<Schedule> {
        let conn = self.write();
        let found = need_schedule(&conn, workspace, id)?;
        need_open_project(&conn, workspace, &found.project_id)?;
        conn.execute(
            "UPDATE scheduled_tasks SET enabled = 1, next_run_at = ?3, updated_at = ?4
             WHERE workspace_id = ?1 AND id = ?2",
            params![workspace, id, next_run_at, now_ms()],
        )
        .map_err(db)?;
        need_schedule(&conn, workspace, id)
    }

    pub fn disable_schedule(&self, workspace: &str, id: &str) -> Result<Schedule> {
        let conn = self.write();
        conn.execute(
            "UPDATE scheduled_tasks SET enabled = 0, next_run_at = NULL, updated_at = ?3
             WHERE workspace_id = ?1 AND id = ?2",
            params![workspace, id, now_ms()],
        )
        .map_err(db)?;
        need_schedule(&conn, workspace, id)
    }

    pub fn delete_schedule(&self, workspace: &str, id: &str) -> Result<()> {
        let conn = self.write();
        need_schedule(&conn, workspace, id)?;
        conn.execute(
            "DELETE FROM scheduled_tasks WHERE workspace_id = ?1 AND id = ?2",
            [workspace, id],
        )
        .map_err(db)?;
        Ok(())
    }

    pub fn due_schedules(&self, workspace: &str, now: i64) -> Result<Vec<Schedule>> {
        let conn = self.read();
        let mut statement = conn
            .prepare(&format!(
                "{SCHEDULE_SQL} AND enabled = 1 AND next_run_at <= ?2 AND running_until <= ?2
                 AND {ACTIVE_PROJECT} ORDER BY next_run_at, id"
            ))
            .map_err(db)?;
        let rows = statement
            .query_map(params![workspace, now], schedule_row)
            .map_err(db)?;
        collect(rows)
    }

    pub fn claim_schedule(
        &self,
        workspace: &str,
        due: &Schedule,
        following: Option<i64>,
        now: i64,
    ) -> Result<bool> {
        let until = now + i64::from(due.task.max_minutes) * 60_000 + SETTLING_MS;
        let claimed = self
            .write()
            .execute(
                &format!(
                    "UPDATE scheduled_tasks SET next_run_at = ?4, enabled = ?4 IS NOT NULL,
                     running_until = ?5, last_run_at = ?6, last_note = '', updated_at = ?6
                     WHERE workspace_id = ?1 AND id = ?2 AND enabled = 1 AND next_run_at = ?3
                     AND running_until <= ?6 AND {ACTIVE_PROJECT}"
                ),
                params![workspace, due.id, due.next_run_at, following, until, now],
            )
            .map_err(db)?;
        Ok(claimed == 1)
    }

    pub fn finish_schedule(&self, workspace: &str, id: &str, note: &str) -> Result<()> {
        self.write()
            .execute(
                "UPDATE scheduled_tasks SET running_until = 0, last_note = ?3, updated_at = ?4
                 WHERE workspace_id = ?1 AND id = ?2",
                params![workspace, id, note, now_ms()],
            )
            .map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LOCAL_WORKSPACE, NewProject};

    const HERE: &str = LOCAL_WORKSPACE;

    fn weekly() -> NewSchedule {
        NewSchedule {
            instruction: "sum up the week".into(),
            provider: "local".into(),
            repeats: Repeats::Weekly,
            time_zone: "Europe/Belgrade".into(),
            starts_at: 1_000,
            max_minutes: 1,
            max_steps: 10,
        }
    }

    fn project(store: &Store) -> String {
        let new = NewProject {
            name: "p".into(),
            ..NewProject::default()
        };
        store.create_project(HERE, &new, "owner").unwrap().id
    }

    fn enabled(store: &Store, project: &str) -> Schedule {
        let added = store.add_schedule(HERE, project, &weekly(), "ann").unwrap();
        store.enable_schedule(HERE, &added.id, 1_000).unwrap()
    }

    #[test]
    fn a_new_schedule_is_off_and_never_due() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let project = project(&store);
        let added = store
            .add_schedule(HERE, &project, &weekly(), "ann")
            .unwrap();
        assert!(!added.enabled);
        assert_eq!(added.next_run_at, None);
        assert!(store.due_schedules(HERE, i64::MAX).unwrap().is_empty());
    }

    #[test]
    fn a_claimed_run_is_a_running_task_until_it_ends_or_runs_out() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let project = project(&store);
        enabled(&store, &project);
        assert!(!store.task_running(2_000).unwrap());
        let due = store.due_schedules(HERE, 2_000).unwrap().remove(0);
        assert!(store.claim_schedule(HERE, &due, None, 2_000).unwrap());
        assert!(store.task_running(2_001).unwrap());
        assert!(!store.task_running(i64::MAX).unwrap());
        store.finish_schedule(HERE, &due.id, "done").unwrap();
        assert!(!store.task_running(2_001).unwrap());
    }

    #[test]
    fn a_missed_run_is_claimed_once_also_by_two_servers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lumen.db");
        let first = Store::open(&path).unwrap();
        let second = Store::open(&path).unwrap();
        let project = project(&first);
        enabled(&first, &project);
        let weeks_late = 3_000_000_000;
        let seen_by_first = first.due_schedules(HERE, weeks_late).unwrap();
        let seen_by_second = second.due_schedules(HERE, weeks_late).unwrap();
        assert_eq!((seen_by_first.len(), seen_by_second.len()), (1, 1));
        let next = Some(weeks_late + 1);
        assert!(
            first
                .claim_schedule(HERE, &seen_by_first[0], next, weeks_late)
                .unwrap()
        );
        assert!(
            !second
                .claim_schedule(HERE, &seen_by_second[0], next, weeks_late)
                .unwrap()
        );
        assert!(second.due_schedules(HERE, weeks_late).unwrap().is_empty());
    }

    #[test]
    fn a_task_that_still_runs_is_not_started_again() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let project = project(&store);
        let due = enabled(&store, &project);
        assert!(
            store
                .claim_schedule(HERE, &due, Some(2_000), 1_000)
                .unwrap()
        );
        assert!(store.due_schedules(HERE, 2_000).unwrap().is_empty());
        store.finish_schedule(HERE, &due.id, "done").unwrap();
        assert_eq!(store.due_schedules(HERE, 2_000).unwrap().len(), 1);
        assert_eq!(store.schedule(HERE, &due.id).unwrap().last_note, "done");
    }

    #[test]
    fn a_task_that_runs_once_is_off_after_its_run() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let project = project(&store);
        let due = enabled(&store, &project);
        assert!(store.claim_schedule(HERE, &due, None, 1_000).unwrap());
        assert!(!store.schedule(HERE, &due.id).unwrap().enabled);
    }

    #[test]
    fn a_schedule_without_a_limit_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let project = project(&store);
        for (max_minutes, max_steps) in [(0, 1), (1, 0)] {
            let task = NewSchedule {
                max_minutes,
                max_steps,
                ..weekly()
            };
            assert!(store.add_schedule(HERE, &project, &task, "ann").is_err());
        }
    }

    #[test]
    fn schedules_leave_with_their_project() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let project = project(&store);
        let due = enabled(&store, &project);
        store.delete_project(HERE, &project).unwrap();
        assert!(store.schedule(HERE, &due.id).is_err());
    }
}
