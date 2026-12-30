use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::conversation::{
    MessageRole, MessageStatus, NewMessage, add_to_conversation, need_conversation, stored_names,
    stored_parts,
};
use crate::meta::{collect, db};
use crate::repo_task::choose_repository;
use crate::workspace::need_open_project;
use crate::{Part, Store, new_id};

stored_names!(AgentTaskState {
    Running = "running",
    Ended = "ended",
    Interrupted = "interrupted"
});

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AgentTaskLimits {
    pub steps: u32,
    pub seconds: u64,
    pub tokens: u64,
    pub micro_dollars: Option<u64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AgentTaskSpent {
    pub steps: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAgentTask {
    pub conversation_id: String,
    pub request_id: String,
    pub connection_id: String,
    pub model: String,
    pub folder: Option<String>,
    pub repository_id: Option<String>,
    pub text: String,
    pub limits: AgentTaskLimits,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentTask {
    pub id: String,
    pub project_id: String,
    pub conversation_id: String,
    pub question_id: String,
    pub answer_id: String,
    pub connection_id: String,
    pub model: String,
    pub folder: Option<String>,
    pub repository_id: Option<String>,
    pub state: AgentTaskState,
    pub ending: Option<String>,
    pub note: String,
    pub stop_requested: bool,
    pub limits: AgentTaskLimits,
    pub spent: AgentTaskSpent,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub ended_at: Option<i64>,
}

#[derive(Debug, Clone, Copy)]
pub struct AgentTaskEnd<'a> {
    pub ending: &'a str,
    pub note: &'a str,
    pub answer: &'a [Part],
    pub status: MessageStatus,
    pub spent: AgentTaskSpent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentTaskStart {
    Started(Box<AgentTask>),
    AlreadyStarted(Box<AgentTask>),
}

const TASK_SQL: &str = "SELECT id, project_id, conversation_id, question_id, answer_id, connection_id,
    model, folder, state, ending, note, stop_requested, max_steps, max_seconds, max_tokens,
    max_micro_dollars, steps, input_tokens, output_tokens, created_by, created_at, updated_at, ended_at,
    (SELECT repository_id FROM repo_tasks WHERE workspace_id = ?1 AND task_id = agent_tasks.id)
    FROM agent_tasks WHERE workspace_id = ?1";

fn count(row: &Row, column: usize) -> rusqlite::Result<u64> {
    Ok(u64::try_from(row.get::<_, i64>(column)?).unwrap_or(0))
}

fn stored(count: u64) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

fn task_row(row: &Row) -> rusqlite::Result<AgentTask> {
    Ok(AgentTask {
        id: row.get(0)?,
        project_id: row.get(1)?,
        conversation_id: row.get(2)?,
        question_id: row.get(3)?,
        answer_id: row.get(4)?,
        connection_id: row.get(5)?,
        model: row.get(6)?,
        folder: row.get(7)?,
        state: AgentTaskState::parse(&row.get::<_, String>(8)?)?,
        ending: row.get(9)?,
        note: row.get(10)?,
        stop_requested: row.get(11)?,
        limits: AgentTaskLimits {
            steps: row.get(12)?,
            seconds: count(row, 13)?,
            tokens: count(row, 14)?,
            micro_dollars: row
                .get::<_, Option<i64>>(15)?
                .map(|_| count(row, 15))
                .transpose()?,
        },
        spent: AgentTaskSpent {
            steps: row.get(16)?,
            input_tokens: count(row, 17)?,
            output_tokens: count(row, 18)?,
        },
        created_by: row.get(19)?,
        created_at: row.get(20)?,
        updated_at: row.get(21)?,
        ended_at: row.get(22)?,
        repository_id: row.get(23)?,
    })
}

fn find_task(conn: &Connection, workspace: &str, id: &str) -> Result<Option<AgentTask>> {
    conn.query_row(
        &format!("{TASK_SQL} AND id = ?2"),
        [workspace, id],
        task_row,
    )
    .optional()
    .map_err(db)
}

fn need_task(conn: &Connection, workspace: &str, id: &str) -> Result<AgentTask> {
    find_task(conn, workspace, id)?.ok_or_else(|| Error::NotFound(format!("agent task '{id}'")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFolderRecord {
    pub path: String,
    pub set_by: String,
    pub set_at: i64,
}

impl Store {
    pub fn set_project_folder(
        &self,
        workspace: &str,
        project: &str,
        path: &str,
        by: &str,
    ) -> Result<ProjectFolderRecord> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need_open_project(&tx, workspace, project)?;
        let set_at = now_ms();
        tx.execute(
            "INSERT INTO project_folders (project_id, workspace_id, path, set_by, set_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (project_id) DO UPDATE SET path = ?3, set_by = ?4, set_at = ?5",
            params![project, workspace, path, by, set_at],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(ProjectFolderRecord {
            path: path.into(),
            set_by: by.into(),
            set_at,
        })
    }

    pub fn project_folder(
        &self,
        workspace: &str,
        project: &str,
    ) -> Result<Option<ProjectFolderRecord>> {
        self.read()
            .query_row(
                "SELECT path, set_by, set_at FROM project_folders
                 WHERE workspace_id = ?1 AND project_id = ?2",
                [workspace, project],
                |row| {
                    Ok(ProjectFolderRecord {
                        path: row.get(0)?,
                        set_by: row.get(1)?,
                        set_at: row.get(2)?,
                    })
                },
            )
            .optional()
            .map_err(db)
    }

    pub fn clear_project_folder(&self, workspace: &str, project: &str) -> Result<()> {
        self.write()
            .execute(
                "DELETE FROM project_folders WHERE workspace_id = ?1 AND project_id = ?2",
                [workspace, project],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn start_agent_task(
        &self,
        workspace: &str,
        new: &NewAgentTask,
        by: &str,
        most_running: u32,
    ) -> Result<AgentTaskStart> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let conversation = need_conversation(&tx, workspace, &new.conversation_id)?;
        let earlier = tx
            .query_row(
                &format!("{TASK_SQL} AND created_by = ?2 AND request_id = ?3"),
                [workspace, by, &new.request_id],
                task_row,
            )
            .optional()
            .map_err(db)?;
        if let Some(task) = earlier {
            if task.conversation_id != new.conversation_id {
                return Err(Error::Conflict(
                    "this request id already started a task in another conversation".into(),
                ));
            }
            return Ok(AgentTaskStart::AlreadyStarted(Box::new(task)));
        }
        need_open_project(&tx, workspace, &conversation.project_id)?;
        let (here, mine): (u32, u32) = tx
            .query_row(
                "SELECT COUNT(*) FILTER (WHERE conversation_id = ?2),
                        COUNT(*) FILTER (WHERE owner_id = ?3)
                 FROM agent_tasks WHERE workspace_id = ?1 AND state = 'running'",
                [workspace, &new.conversation_id, &self.owner],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(db)?;
        if here > 0 {
            return Err(Error::Conflict(
                "a task is already running in this conversation".into(),
            ));
        }
        if mine >= most_running {
            return Err(Error::Conflict(format!(
                "{most_running} tasks are already running; wait for one to end or stop one"
            )));
        }
        let question = NewMessage {
            role: MessageRole::User,
            parts: vec![Part::text(&new.text)],
            status: MessageStatus::Done,
            ..Default::default()
        };
        let question_id = add_to_conversation(
            &tx,
            &self.owner,
            workspace,
            &new.conversation_id,
            &question,
            by,
        )?;
        let answer = NewMessage {
            parent_id: Some(question_id.clone()),
            role: MessageRole::Assistant,
            connection_id: Some(new.connection_id.clone()),
            model: Some(new.model.clone()),
            status: MessageStatus::Streaming,
            ..Default::default()
        };
        let answer_id = add_to_conversation(
            &tx,
            &self.owner,
            workspace,
            &new.conversation_id,
            &answer,
            by,
        )?;
        let id = new_id();
        tx.execute(
            "INSERT INTO agent_tasks (id, workspace_id, project_id, conversation_id, question_id,
             answer_id, request_id, connection_id, model, folder, state, max_steps, max_seconds,
             max_tokens, max_micro_dollars, owner_id, heartbeat_at, created_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'running', ?11, ?12, ?13, ?14, ?15, ?16,
             ?17, ?16, ?16)",
            params![
                id,
                workspace,
                conversation.project_id,
                new.conversation_id,
                question_id,
                answer_id,
                new.request_id,
                new.connection_id,
                new.model,
                new.folder,
                new.limits.steps,
                stored(new.limits.seconds),
                stored(new.limits.tokens),
                new.limits.micro_dollars.map(stored),
                self.owner,
                now_ms(),
                by
            ],
        )
        .map_err(db)?;
        if let Some(repository) = &new.repository_id {
            choose_repository(&tx, workspace, &conversation.project_id, &id, repository)?;
        }
        let task = need_task(&tx, workspace, &id)?;
        tx.commit().map_err(db)?;
        Ok(AgentTaskStart::Started(Box::new(task)))
    }

    pub fn agent_task(&self, workspace: &str, id: &str) -> Result<Option<AgentTask>> {
        find_task(&self.read(), workspace, id)
    }

    pub fn agent_tasks_of(&self, workspace: &str, conversation: &str) -> Result<Vec<AgentTask>> {
        let conn = self.read();
        need_conversation(&conn, workspace, conversation)?;
        let mut statement = conn
            .prepare(&format!(
                "{TASK_SQL} AND conversation_id = ?2 ORDER BY rowid"
            ))
            .map_err(db)?;
        collect(
            statement
                .query_map([workspace, conversation], task_row)
                .map_err(db)?,
        )
    }

    pub fn request_agent_stop(&self, workspace: &str, id: &str) -> Result<AgentTask> {
        let conn = self.write();
        conn.execute(
            "UPDATE agent_tasks SET stop_requested = 1, updated_at = ?3
             WHERE workspace_id = ?1 AND id = ?2 AND state = 'running' AND stop_requested = 0",
            params![workspace, id, now_ms()],
        )
        .map_err(db)?;
        need_task(&conn, workspace, id)
    }

    pub fn note_agent_progress(
        &self,
        workspace: &str,
        id: &str,
        spent: AgentTaskSpent,
    ) -> Result<bool> {
        let stop = self
            .write()
            .query_row(
                "UPDATE agent_tasks SET steps = ?3, input_tokens = ?4, output_tokens = ?5,
                 heartbeat_at = ?6, updated_at = ?6
                 WHERE workspace_id = ?1 AND id = ?2 AND state = 'running' AND owner_id = ?7
                 RETURNING stop_requested",
                params![
                    workspace,
                    id,
                    spent.steps,
                    stored(spent.input_tokens),
                    stored(spent.output_tokens),
                    now_ms(),
                    self.owner
                ],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?;
        Ok(stop.unwrap_or(true))
    }

    pub fn finish_agent_task(&self, workspace: &str, id: &str, end: &AgentTaskEnd) -> Result<()> {
        let answer = stored_parts(end.answer)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let now = now_ms();
        let answer_id: String = tx
            .query_row(
                "UPDATE agent_tasks SET state = 'ended', ending = ?3, note = ?4, steps = ?5,
                 input_tokens = ?6, output_tokens = ?7, updated_at = ?8, ended_at = ?8
                 WHERE workspace_id = ?1 AND id = ?2 AND state = 'running' AND owner_id = ?9
                 RETURNING answer_id",
                params![
                    workspace,
                    id,
                    end.ending,
                    end.note,
                    end.spent.steps,
                    stored(end.spent.input_tokens),
                    stored(end.spent.output_tokens),
                    now,
                    self.owner
                ],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?
            .ok_or_else(|| {
                Error::Invalid(format!(
                    "agent task '{id}' is not being run by this process"
                ))
            })?;
        tx.execute(
            "UPDATE messages SET parts = ?3, status = ?4, updated_at = ?5
             WHERE workspace_id = ?1 AND id = ?2 AND status = 'streaming'",
            params![workspace, answer_id, answer, end.status.as_str(), now],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn interrupt_agent_task(&self, workspace: &str, id: &str) -> Result<AgentTask> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let now = now_ms();
        let answer_id: Option<String> = tx
            .query_row(
                "UPDATE agent_tasks SET state = 'interrupted', updated_at = ?3, ended_at = ?3
                 WHERE workspace_id = ?1 AND id = ?2 AND state = 'running' AND owner_id = ?4
                 RETURNING answer_id",
                params![workspace, id, now, self.owner],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?;
        if let Some(answer_id) = answer_id {
            tx.execute(
                "UPDATE messages SET status = 'stopped', updated_at = ?3
                 WHERE workspace_id = ?1 AND id = ?2 AND status = 'streaming'",
                params![workspace, answer_id, now],
            )
            .map_err(db)?;
        }
        let task = need_task(&tx, workspace, id)?;
        tx.commit().map_err(db)?;
        Ok(task)
    }
}

#[cfg(test)]
mod tests {
    use lumen_core::{Error, now_ms};

    use super::{
        AgentTask, AgentTaskEnd, AgentTaskLimits, AgentTaskSpent, AgentTaskStart, AgentTaskState,
        NewAgentTask,
    };
    use crate::{
        LOCAL_WORKSPACE as HERE, MessageStatus, NewMessage, NewProject, Project, ProjectChange,
        ProjectStatus, Store,
    };

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, store)
    }

    fn project(store: &Store, name: &str) -> Project {
        let new = NewProject {
            name: name.into(),
            ..Default::default()
        };
        store.create_project(HERE, &new, "ana").unwrap()
    }

    fn running_task(store: &Store, project: &str, id: &str) -> String {
        let chat = store
            .create_conversation(HERE, project, "Task", "ana")
            .unwrap();
        let message = store
            .add_message(HERE, &chat.id, &NewMessage::default(), "ana")
            .unwrap();
        store
            .write()
            .execute(
                "INSERT INTO agent_tasks (id, workspace_id, project_id, conversation_id, question_id,
                 answer_id, request_id, connection_id, model, state, max_steps, max_seconds,
                 max_tokens, owner_id, heartbeat_at, created_by, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?1, 'c', 'm', 'running', 1, 1, 1, 'o', 0, 'ana', 0, 0)",
                [id, HERE, project, &chat.id, &message.id],
            )
            .unwrap();
        chat.id
    }

    fn stops(store: &Store) -> Vec<(String, bool)> {
        let conn = store.read();
        let mut statement = conn
            .prepare("SELECT id, stop_requested FROM agent_tasks ORDER BY id")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    fn chat(store: &Store) -> String {
        let mine = project(store, "mine");
        store
            .create_conversation(HERE, &mine.id, "Task", "ana")
            .unwrap()
            .id
    }

    fn asked(conversation: &str, request: &str) -> NewAgentTask {
        NewAgentTask {
            conversation_id: conversation.into(),
            request_id: request.into(),
            connection_id: "c".into(),
            model: "m".into(),
            folder: Some("/a".into()),
            repository_id: None,
            text: "Sort the files".into(),
            limits: AgentTaskLimits {
                steps: 20,
                seconds: 600,
                tokens: 200_000,
                micro_dollars: None,
            },
        }
    }

    fn started(store: &Store, new: &NewAgentTask) -> AgentTask {
        match store.start_agent_task(HERE, new, "ana", 2).unwrap() {
            AgentTaskStart::Started(task) => *task,
            AgentTaskStart::AlreadyStarted(task) => panic!("{} was there", task.id),
        }
    }

    fn statuses(store: &Store, conversation: &str) -> Vec<MessageStatus> {
        store
            .messages(HERE, conversation)
            .unwrap()
            .iter()
            .map(|message| message.status)
            .collect()
    }

    const SPENT: AgentTaskSpent = AgentTaskSpent {
        steps: 3,
        input_tokens: 40,
        output_tokens: 5,
    };

    fn end(ending: &str) -> AgentTaskEnd<'_> {
        AgentTaskEnd {
            ending,
            note: "",
            answer: &[],
            status: MessageStatus::Stopped,
            spent: SPENT,
        }
    }

    #[test]
    fn a_started_task_is_running_until_it_is_interrupted() {
        let (_dir, store) = store();
        let chat = chat(&store);
        assert!(!store.task_running(0).unwrap());
        let task = started(&store, &asked(&chat, "r1"));
        assert!(store.task_running(0).unwrap());
        store.interrupt_agent_task(HERE, &task.id).unwrap();
        assert!(!store.task_running(0).unwrap());
    }

    #[test]
    fn starting_twice_starts_one_task() {
        let (_dir, store) = store();
        let chat = chat(&store);
        let first = started(&store, &asked(&chat, "r1"));
        let second = store
            .start_agent_task(HERE, &asked(&chat, "r1"), "ana", 2)
            .unwrap();
        assert_eq!(
            second,
            AgentTaskStart::AlreadyStarted(Box::new(first.clone()))
        );
        assert_eq!(
            statuses(&store, &chat),
            [MessageStatus::Done, MessageStatus::Streaming]
        );
        assert_eq!(store.agent_tasks_of(HERE, &chat).unwrap(), [first]);
    }

    #[test]
    fn one_task_runs_in_a_conversation_and_two_in_a_server() {
        let (_dir, store) = store();
        let one = chat(&store);
        let two = chat(&store);
        let three = chat(&store);
        started(&store, &asked(&one, "r1"));
        let same = store.start_agent_task(HERE, &asked(&one, "r2"), "ana", 2);
        assert!(matches!(same, Err(Error::Conflict(_))));
        started(&store, &asked(&two, "r3"));
        let third = store.start_agent_task(HERE, &asked(&three, "r4"), "ana", 2);
        assert!(matches!(third, Err(Error::Conflict(_))));
        assert_eq!(statuses(&store, &three), []);
    }

    #[test]
    fn a_stop_reaches_the_runner_and_an_ended_task_takes_no_more() {
        let (_dir, store) = store();
        let chat = chat(&store);
        let task = started(&store, &asked(&chat, "r1"));
        assert!(!store.note_agent_progress(HERE, &task.id, SPENT).unwrap());
        assert!(
            store
                .request_agent_stop(HERE, &task.id)
                .unwrap()
                .stop_requested
        );
        assert!(store.note_agent_progress(HERE, &task.id, SPENT).unwrap());
        store
            .finish_agent_task(HERE, &task.id, &end("stopped"))
            .unwrap();
        assert_eq!(
            statuses(&store, &chat),
            [MessageStatus::Done, MessageStatus::Stopped]
        );
        let ended = store.agent_task(HERE, &task.id).unwrap().unwrap();
        assert_eq!(ended.state, AgentTaskState::Ended);
        assert_eq!(ended.ending.as_deref(), Some("stopped"));
        assert_eq!(ended.spent, SPENT);
        assert!(
            store
                .finish_agent_task(HERE, &task.id, &end("answered"))
                .is_err()
        );
        assert!(store.note_agent_progress(HERE, &task.id, SPENT).unwrap());
    }

    #[test]
    fn another_workspace_sees_and_stops_nothing() {
        let (_dir, store) = store();
        let chat = chat(&store);
        let task = started(&store, &asked(&chat, "r1"));
        assert_eq!(store.agent_task("far", &task.id).unwrap(), None);
        assert!(store.request_agent_stop("far", &task.id).is_err());
        assert!(
            store
                .finish_agent_task("far", &task.id, &end("answered"))
                .is_err()
        );
        assert!(
            !store
                .agent_task(HERE, &task.id)
                .unwrap()
                .unwrap()
                .stop_requested
        );
    }

    #[test]
    fn a_task_whose_server_went_silent_is_interrupted() {
        let (dir, first) = store();
        let chat = chat(&first);
        let task = started(&first, &asked(&chat, "r1"));
        let other = Store::open(&dir.path().join("lumen.db")).unwrap();
        other.expire_leases(now_ms() + 1_000).unwrap();
        assert_eq!(
            other.agent_task(HERE, &task.id).unwrap().unwrap().state,
            AgentTaskState::Running
        );
        first.renew_leases(now_ms() - 3_600_000).unwrap();
        drop(first);
        other.expire_leases(now_ms()).unwrap();
        let after = other.agent_task(HERE, &task.id).unwrap().unwrap();
        assert_eq!(after.state, AgentTaskState::Interrupted);
        assert!(after.ended_at.is_some());
        assert_eq!(
            statuses(&other, &chat),
            [MessageStatus::Done, MessageStatus::Stopped]
        );
    }

    #[test]
    fn a_project_has_one_folder_until_it_is_cleared() {
        let (_dir, store) = store();
        let mine = project(&store, "mine");
        assert_eq!(store.project_folder(HERE, &mine.id).unwrap(), None);
        store
            .set_project_folder(HERE, &mine.id, "/a", "ana")
            .unwrap();
        let second = store
            .set_project_folder(HERE, &mine.id, "/b", "ben")
            .unwrap();
        assert_eq!(store.project_folder(HERE, &mine.id).unwrap(), Some(second));
        assert_eq!(store.project_folder("far", &mine.id).unwrap(), None);
        store.clear_project_folder("far", &mine.id).unwrap();
        assert!(store.project_folder(HERE, &mine.id).unwrap().is_some());
        store.clear_project_folder(HERE, &mine.id).unwrap();
        assert_eq!(store.project_folder(HERE, &mine.id).unwrap(), None);
    }

    #[test]
    fn an_archived_or_unknown_project_gets_no_folder() {
        let (_dir, store) = store();
        let old = project(&store, "old");
        let archived = ProjectChange {
            status: Some(ProjectStatus::Archived),
            ..Default::default()
        };
        store.update_project(HERE, &old.id, &archived).unwrap();
        let refused = store.set_project_folder(HERE, &old.id, "/a", "ana");
        assert!(matches!(refused, Err(Error::Conflict(_))));
        let unknown = store.set_project_folder(HERE, "nobody", "/a", "ana");
        assert!(matches!(unknown, Err(Error::NotFound(_))));
    }

    #[test]
    fn a_deleted_project_leaves_no_folder_and_no_task() {
        let (_dir, store) = store();
        let gone = project(&store, "gone");
        let kept = project(&store, "kept");
        for (project, id) in [(&gone, "t-gone"), (&kept, "t-kept")] {
            store
                .set_project_folder(HERE, &project.id, "/a", "ana")
                .unwrap();
            running_task(&store, &project.id, id);
        }
        store.delete_project(HERE, &gone.id).unwrap();
        assert_eq!(store.project_folder(HERE, &gone.id).unwrap(), None);
        assert!(store.project_folder(HERE, &kept.id).unwrap().is_some());
        assert_eq!(stops(&store), [("t-kept".to_string(), false)]);
    }

    #[test]
    fn deleting_a_conversation_asks_its_task_to_stop() {
        let (_dir, store) = store();
        let mine = project(&store, "mine");
        let chat = running_task(&store, &mine.id, "t-a");
        running_task(&store, &mine.id, "t-b");
        store.delete_conversation(HERE, &chat).unwrap();
        assert_eq!(
            stops(&store),
            [("t-a".to_string(), true), ("t-b".to_string(), false)]
        );
    }
}
