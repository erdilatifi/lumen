use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::meta::{Store, collect, db, to_json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoTask {
    pub task_id: String,
    pub repository_id: String,
    pub branch: Option<String>,
    pub base_commit: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewCheckRun<'a> {
    pub id: &'a str,
    pub task_id: &'a str,
    pub command_id: &'a str,
    pub argv: &'a [String],
    pub content: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct CheckRunEnd<'a> {
    pub ending: &'a str,
    pub exit_code: Option<i32>,
    pub content: Option<&'a str>,
    pub output: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckRun {
    pub id: String,
    pub task_id: String,
    pub command_id: String,
    pub argv: Vec<String>,
    pub content_before: String,
    pub content_after: Option<String>,
    pub ending: Option<String>,
    pub exit_code: Option<i32>,
    pub output: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
}

impl CheckRun {
    pub fn passed_for(&self, content: &str) -> bool {
        self.exit_code == Some(0)
            && self.content_before == content
            && self.content_after.as_deref() == Some(content)
    }
}

const RUN_SQL: &str = "SELECT id, task_id, command_id, argv, content_before, content_after,
    ending, exit_code, output, started_at, ended_at FROM check_runs WHERE workspace_id = ?1";

fn run_row(row: &Row) -> rusqlite::Result<CheckRun> {
    let argv: String = row.get(3)?;
    Ok(CheckRun {
        id: row.get(0)?,
        task_id: row.get(1)?,
        command_id: row.get(2)?,
        argv: serde_json::from_str(&argv).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, Box::new(e))
        })?,
        content_before: row.get(4)?,
        content_after: row.get(5)?,
        ending: row.get(6)?,
        exit_code: row.get(7)?,
        output: row.get(8)?,
        started_at: row.get(9)?,
        ended_at: row.get(10)?,
    })
}

fn may_be_run(conn: &Connection, workspace: &str, run: &NewCheckRun) -> Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM repo_tasks t
             JOIN agent_tasks a ON a.id = t.task_id
             JOIN repository_commands c ON c.repository_id = t.repository_id
             WHERE t.workspace_id = ?1 AND a.workspace_id = ?1 AND c.workspace_id = ?1
               AND t.task_id = ?2 AND a.state = 'running' AND c.id = ?3 AND c.argv = ?4)",
        params![workspace, run.task_id, run.command_id, to_json(&run.argv)],
        |row| row.get(0),
    )
    .map_err(db)
}

pub(crate) fn choose_repository(
    conn: &Connection,
    workspace: &str,
    project: &str,
    task: &str,
    repository: &str,
) -> Result<()> {
    let added = conn
        .execute(
            "INSERT INTO repo_tasks (task_id, workspace_id, repository_id)
             SELECT ?4, ?1, id FROM repositories
             WHERE workspace_id = ?1 AND project_id = ?2 AND id = ?3",
            [workspace, project, repository, task],
        )
        .map_err(db)?;
    if added == 0 {
        return Err(Error::NotFound(format!("repository '{repository}'")));
    }
    Ok(())
}

impl Store {
    pub fn repo_task(&self, workspace: &str, task: &str) -> Result<Option<RepoTask>> {
        self.read()
            .query_row(
                "SELECT task_id, repository_id, branch, base_commit FROM repo_tasks
                 WHERE workspace_id = ?1 AND task_id = ?2",
                [workspace, task],
                |row| {
                    Ok(RepoTask {
                        task_id: row.get(0)?,
                        repository_id: row.get(1)?,
                        branch: row.get(2)?,
                        base_commit: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(db)
    }

    pub fn note_worktree(
        &self,
        workspace: &str,
        task: &str,
        branch: &str,
        base_commit: &str,
    ) -> Result<()> {
        let noted = self
            .write()
            .execute(
                "UPDATE repo_tasks SET branch = ?3, base_commit = ?4
                 WHERE workspace_id = ?1 AND task_id = ?2 AND branch IS NULL",
                [workspace, task, branch, base_commit],
            )
            .map_err(db)?;
        if noted == 0 {
            return Err(Error::Conflict(format!(
                "task '{task}' has no repository or already has a worktree"
            )));
        }
        Ok(())
    }

    pub fn start_check_run(&self, workspace: &str, run: &NewCheckRun) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        if !may_be_run(&tx, workspace, run)? {
            return Err(Error::Invalid(
                "this command is not confirmed for the repository of a running task".into(),
            ));
        }
        tx.execute(
            "INSERT INTO check_runs (id, workspace_id, task_id, command_id, argv,
             content_before, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                run.id,
                workspace,
                run.task_id,
                run.command_id,
                to_json(&run.argv),
                run.content,
                now_ms()
            ],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn end_check_run(&self, workspace: &str, id: &str, end: &CheckRunEnd) -> Result<()> {
        let ended = self
            .write()
            .execute(
                "UPDATE check_runs SET ending = ?3, exit_code = ?4, content_after = ?5,
                 output = ?6, ended_at = ?7
                 WHERE workspace_id = ?1 AND id = ?2 AND ending IS NULL",
                params![
                    workspace,
                    id,
                    end.ending,
                    end.exit_code,
                    end.content,
                    end.output,
                    now_ms()
                ],
            )
            .map_err(db)?;
        if ended == 0 {
            return Err(Error::NotFound(format!("running command '{id}'")));
        }
        Ok(())
    }

    pub fn check_run(&self, workspace: &str, id: &str) -> Result<Option<CheckRun>> {
        self.read()
            .query_row(&format!("{RUN_SQL} AND id = ?2"), [workspace, id], run_row)
            .optional()
            .map_err(db)
    }

    pub fn check_runs(&self, workspace: &str, task: &str) -> Result<Vec<CheckRun>> {
        let conn = self.read();
        let mut statement = conn
            .prepare(&format!("{RUN_SQL} AND task_id = ?2 ORDER BY rowid"))
            .map_err(db)?;
        collect(
            statement
                .query_map([workspace, task], run_row)
                .map_err(db)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use lumen_core::Error;

    use super::{CheckRunEnd, NewCheckRun};
    use crate::{
        AgentTaskLimits, AgentTaskStart, ConfirmedCommand, LOCAL_WORKSPACE as HERE, NewAgentTask,
        NewProject, NewRepository, Store,
    };

    struct Made {
        _dir: tempfile::TempDir,
        store: Store,
        project: String,
        repository: String,
        command: ConfirmedCommand,
        task: String,
    }

    fn a_project(store: &Store, name: &str) -> (String, String) {
        let new = NewProject {
            name: name.into(),
            ..NewProject::default()
        };
        let project = store.create_project(HERE, &new, "ana").unwrap().id;
        let new = NewRepository {
            project_id: project.clone(),
            path: format!("/code/{name}"),
            main_branch: "main".into(),
        };
        let repository = store.add_repository(HERE, &new, "ana").unwrap().id;
        (project, repository)
    }

    fn start(store: &Store, project: &str, repository: &str) -> Result<String, Error> {
        let chat = store.create_conversation(HERE, project, "Task", "ana")?;
        let new = NewAgentTask {
            conversation_id: chat.id.clone(),
            request_id: chat.id,
            connection_id: "c".into(),
            model: "m".into(),
            folder: None,
            repository_id: Some(repository.into()),
            text: "Fix the test".into(),
            limits: AgentTaskLimits::default(),
        };
        match store.start_agent_task(HERE, &new, "ana", 8)? {
            AgentTaskStart::Started(task) => {
                assert_eq!(task.repository_id.as_deref(), Some(repository));
                Ok(task.id)
            }
            AgentTaskStart::AlreadyStarted(task) => panic!("{} was there", task.id),
        }
    }

    fn made() -> Made {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let (project, repository) = a_project(&store, "tool");
        let argv = ["cargo".into(), "test".into()];
        let command = store
            .confirm_command(HERE, &repository, &argv, "ana")
            .unwrap();
        let task = start(&store, &project, &repository).unwrap();
        Made {
            _dir: dir,
            store,
            project,
            repository,
            command,
            task,
        }
    }

    impl Made {
        fn begin(&self, content: &str) -> Result<String, Error> {
            let id = crate::new_id();
            self.store.start_check_run(
                HERE,
                &NewCheckRun {
                    id: &id,
                    task_id: &self.task,
                    command_id: &self.command.id,
                    argv: &self.command.argv,
                    content,
                },
            )?;
            Ok(id)
        }

        fn end(&self, run: &str, exit_code: i32, content: Option<&str>) {
            let end = CheckRunEnd {
                ending: "exited",
                exit_code: Some(exit_code),
                content,
                output: "ok",
            };
            self.store.end_check_run(HERE, run, &end).unwrap();
        }
    }

    #[test]
    fn a_task_takes_only_a_repository_of_its_own_project() {
        let made = made();
        let (_, elsewhere) = a_project(&made.store, "other");
        let refused = start(&made.store, &made.project, &elsewhere);
        assert!(matches!(refused, Err(Error::NotFound(_))), "{refused:?}");
        let running = made.store.repo_task(HERE, &made.task).unwrap().unwrap();
        assert_eq!(running.repository_id, made.repository);
        assert_eq!(made.store.repo_task("elsewhere", &made.task).unwrap(), None);
    }

    #[test]
    fn a_worktree_is_noted_once() {
        let made = made();
        let note = |branch| made.store.note_worktree(HERE, &made.task, branch, "abc");
        note("lumen/one").unwrap();
        assert!(matches!(note("lumen/two"), Err(Error::Conflict(_))));
        let kept = made.store.repo_task(HERE, &made.task).unwrap().unwrap();
        assert_eq!(kept.branch.as_deref(), Some("lumen/one"));
        assert_eq!(kept.base_commit.as_deref(), Some("abc"));
    }

    #[test]
    fn a_command_runs_only_while_it_is_confirmed_and_the_task_runs() {
        let made = made();
        let changed = NewCheckRun {
            id: "changed",
            task_id: &made.task,
            command_id: &made.command.id,
            argv: &["cargo".into(), "publish".into()],
            content: "a",
        };
        assert!(made.store.start_check_run(HERE, &changed).is_err());
        made.begin("a").unwrap();
        made.store
            .withdraw_command(HERE, &made.repository, &made.command.id)
            .unwrap();
        assert!(made.begin("a").is_err());
        let argv = &made.command.argv;
        let back = made
            .store
            .confirm_command(HERE, &made.repository, argv, "ana")
            .unwrap();
        let again = NewCheckRun {
            id: "again",
            command_id: &back.id,
            argv,
            ..changed
        };
        made.store.start_check_run(HERE, &again).unwrap();
        made.store.interrupt_agent_task(HERE, &made.task).unwrap();
        let late = NewCheckRun {
            id: "late",
            ..again
        };
        assert!(made.store.start_check_run(HERE, &late).is_err());
    }

    #[test]
    fn a_run_proves_only_the_content_it_started_and_ended_with() {
        let made = made();
        for (exit_code, after) in [(0, Some("a")), (0, Some("b")), (0, None), (1, Some("a"))] {
            let run = made.begin("a").unwrap();
            made.end(&run, exit_code, after);
        }
        made.begin("a").unwrap();
        let runs = made.store.check_runs(HERE, &made.task).unwrap();
        let proof: Vec<bool> = runs.iter().map(|run| run.passed_for("a")).collect();
        assert_eq!(proof, [true, false, false, false, false]);
        assert!(!runs[0].passed_for("b"));
        let one = made.store.check_run(HERE, &runs[1].id).unwrap();
        assert_eq!(one.as_ref(), Some(&runs[1]));
        assert_eq!(
            made.store.check_run("elsewhere", &runs[1].id).unwrap(),
            None
        );
        let end = CheckRunEnd {
            ending: "exited",
            exit_code: Some(0),
            content: Some("a"),
            output: "",
        };
        assert!(made.store.end_check_run(HERE, &runs[3].id, &end).is_err());
        assert!(
            made.store
                .check_runs("elsewhere", &made.task)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_removed_repository_takes_its_runs_along_and_leaves_the_task() {
        let made = made();
        made.begin("a").unwrap();
        made.store
            .remove_repository(HERE, &made.repository)
            .unwrap();
        assert_eq!(made.store.repo_task(HERE, &made.task).unwrap(), None);
        assert!(made.store.check_runs(HERE, &made.task).unwrap().is_empty());
        let task = made.store.agent_task(HERE, &made.task).unwrap().unwrap();
        assert_eq!(task.repository_id, None);
    }
}
