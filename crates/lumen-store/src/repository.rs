use lumen_core::fold::unseen;
use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use utoipa::ToSchema;

use crate::meta::{Store, collect, db, to_json};
use crate::new_id;
use crate::workspace::need_open_project;

const MAX_PATH_CHARS: usize = 4096;
const MAX_BRANCH_CHARS: usize = 200;
const MAX_ARGUMENTS: usize = 64;
const MAX_ARGUMENT_CHARS: usize = 1000;

const REPOSITORY_SQL: &str =
    "SELECT r.id, r.project_id, r.path, r.main_branch, r.created_by, r.created_at
    FROM repositories r JOIN projects p ON p.id = r.project_id
    WHERE r.workspace_id = ?1 AND p.deleted_at IS NULL";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Repository {
    pub id: String,
    pub project_id: String,
    pub path: String,
    pub main_branch: String,
    pub created_by: String,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct NewRepository {
    pub project_id: String,
    pub path: String,
    pub main_branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ConfirmedCommand {
    pub id: String,
    pub argv: Vec<String>,
    pub confirmed_by: String,
    pub confirmed_at: i64,
}

fn repository_row(r: &Row) -> rusqlite::Result<Repository> {
    Ok(Repository {
        id: r.get(0)?,
        project_id: r.get(1)?,
        path: r.get(2)?,
        main_branch: r.get(3)?,
        created_by: r.get(4)?,
        created_at: r.get(5)?,
    })
}

fn command_row(r: &Row) -> rusqlite::Result<ConfirmedCommand> {
    let argv: String = r.get(1)?;
    Ok(ConfirmedCommand {
        id: r.get(0)?,
        argv: serde_json::from_str(&argv).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(1, rusqlite::types::Type::Text, Box::new(e))
        })?,
        confirmed_by: r.get(2)?,
        confirmed_at: r.get(3)?,
    })
}

fn shown_as_written(text: &str) -> bool {
    !text
        .chars()
        .any(|c| unseen(c) || c.is_control() || (c.is_whitespace() && c != ' '))
}

fn check_text(what: &str, text: &str, max: usize) -> Result<()> {
    if text.trim().is_empty() || text.chars().count() > max || !shown_as_written(text) {
        return Err(Error::Invalid(format!(
            "{what} must be 1 to {max} characters, all of them visible"
        )));
    }
    Ok(())
}

fn check_command(argv: &[String]) -> Result<()> {
    let Some((program, arguments)) = argv.split_first() else {
        return Err(Error::Invalid("a command needs a program".into()));
    };
    if argv.len() > MAX_ARGUMENTS {
        return Err(Error::Invalid(format!(
            "a command has at most {MAX_ARGUMENTS} parts"
        )));
    }
    check_text("the program", program, MAX_ARGUMENT_CHARS)?;
    if arguments
        .iter()
        .any(|a| a.chars().count() > MAX_ARGUMENT_CHARS || !shown_as_written(a))
    {
        return Err(Error::Invalid(format!(
            "an argument must be at most {MAX_ARGUMENT_CHARS} characters, all of them visible"
        )));
    }
    Ok(())
}

fn need_repository(conn: &Connection, workspace: &str, id: &str) -> Result<Repository> {
    conn.query_row(
        &format!("{REPOSITORY_SQL} AND r.id = ?2"),
        params![workspace, id],
        repository_row,
    )
    .optional()
    .map_err(db)?
    .ok_or_else(|| Error::NotFound(format!("repository '{id}'")))
}

impl Store {
    pub fn add_repository(
        &self,
        workspace: &str,
        new: &NewRepository,
        by: &str,
    ) -> Result<Repository> {
        check_text("the path", &new.path, MAX_PATH_CHARS)?;
        check_text("the main branch", &new.main_branch, MAX_BRANCH_CHARS)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need_open_project(&tx, workspace, &new.project_id)?;
        let id = new_id();
        let added = tx
            .execute(
                "INSERT INTO repositories (id, workspace_id, project_id, path, main_branch, created_by, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
                 ON CONFLICT (project_id, path) DO NOTHING",
                params![id, workspace, new.project_id, new.path, new.main_branch, by, now_ms()],
            )
            .map_err(db)?;
        if added == 0 {
            return Err(Error::Conflict(
                "the project already has this repository".into(),
            ));
        }
        let repository = need_repository(&tx, workspace, &id)?;
        tx.commit().map_err(db)?;
        Ok(repository)
    }

    pub fn repository(&self, workspace: &str, id: &str) -> Result<Repository> {
        need_repository(&self.read(), workspace, id)
    }

    pub fn repositories(&self, workspace: &str, project: &str) -> Result<Vec<Repository>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{REPOSITORY_SQL} AND r.project_id = ?2 ORDER BY r.created_at, r.id"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(params![workspace, project], repository_row)
                .map_err(db)?,
        )
    }

    pub fn remove_repository(&self, workspace: &str, id: &str) -> Result<()> {
        let conn = self.write();
        need_repository(&conn, workspace, id)?;
        conn.execute(
            "DELETE FROM repositories WHERE workspace_id = ?1 AND id = ?2",
            params![workspace, id],
        )
        .map_err(db)?;
        Ok(())
    }

    pub fn confirm_command(
        &self,
        workspace: &str,
        repository: &str,
        argv: &[String],
        by: &str,
    ) -> Result<ConfirmedCommand> {
        check_command(argv)?;
        let stored = to_json(&argv);
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let found = need_repository(&tx, workspace, repository)?;
        need_open_project(&tx, workspace, &found.project_id)?;
        tx.execute(
            "INSERT INTO repository_commands (id, workspace_id, repository_id, argv, created_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
             ON CONFLICT (repository_id, argv) DO NOTHING",
            params![new_id(), workspace, repository, stored, by, now_ms()],
        )
        .map_err(db)?;
        let command = tx
            .query_row(
                "SELECT id, argv, created_by, created_at FROM repository_commands
                 WHERE workspace_id = ?1 AND repository_id = ?2 AND argv = ?3",
                params![workspace, repository, stored],
                command_row,
            )
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(command)
    }

    pub fn confirmed_commands(
        &self,
        workspace: &str,
        repository: &str,
    ) -> Result<Vec<ConfirmedCommand>> {
        let conn = self.read();
        need_repository(&conn, workspace, repository)?;
        let mut stmt = conn
            .prepare(
                "SELECT id, argv, created_by, created_at FROM repository_commands
                 WHERE workspace_id = ?1 AND repository_id = ?2 ORDER BY created_at, id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![workspace, repository], command_row)
                .map_err(db)?,
        )
    }

    pub fn withdraw_command(&self, workspace: &str, repository: &str, id: &str) -> Result<()> {
        let conn = self.write();
        need_repository(&conn, workspace, repository)?;
        let removed = conn
            .execute(
                "DELETE FROM repository_commands
                 WHERE workspace_id = ?1 AND repository_id = ?2 AND id = ?3",
                params![workspace, repository, id],
            )
            .map_err(db)?;
        if removed == 0 {
            return Err(Error::NotFound(format!("command '{id}'")));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        DEFAULT_PROJECT, LOCAL_WORKSPACE as HERE, NewProject, ProjectChange, ProjectStatus,
    };

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, store)
    }

    fn project(store: &Store) -> String {
        let new = NewProject {
            name: "Tool".into(),
            ..NewProject::default()
        };
        store.create_project(HERE, &new, "owner").unwrap().id
    }

    fn at(project: &str, path: &str) -> NewRepository {
        NewRepository {
            project_id: project.into(),
            path: path.into(),
            main_branch: "main".into(),
        }
    }

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| (*p).into()).collect()
    }

    #[test]
    fn a_path_is_in_a_project_once_and_is_gone_after_removal() {
        let (_dir, store) = store();
        let made = store.add_repository(HERE, &at(DEFAULT_PROJECT, "/work/tool"), "owner");
        let made = made.unwrap();
        let again = store.add_repository(HERE, &at(DEFAULT_PROJECT, "/work/tool"), "owner");
        assert!(matches!(again, Err(Error::Conflict(_))));
        assert_eq!(
            store.repositories(HERE, DEFAULT_PROJECT).unwrap(),
            std::slice::from_ref(&made)
        );
        store
            .confirm_command(HERE, &made.id, &argv(&["cargo", "test"]), "owner")
            .unwrap();
        store.remove_repository(HERE, &made.id).unwrap();
        assert!(matches!(
            store.repository(HERE, &made.id),
            Err(Error::NotFound(_))
        ));
        let back = store.add_repository(HERE, &at(DEFAULT_PROJECT, "/work/tool"), "owner");
        let commands = store.confirmed_commands(HERE, &back.unwrap().id);
        assert!(commands.unwrap().is_empty());
    }

    #[test]
    fn a_command_is_confirmed_once_for_exactly_its_words_and_can_be_withdrawn() {
        let (_dir, store) = store();
        let repo = store.add_repository(HERE, &at(DEFAULT_PROJECT, "/work/tool"), "owner");
        let repo = repo.unwrap().id;
        let test = argv(&["cargo", "test"]);
        let first = store.confirm_command(HERE, &repo, &test, "owner").unwrap();
        let second = store.confirm_command(HERE, &repo, &test, "other").unwrap();
        assert_eq!(first, second);
        store
            .confirm_command(HERE, &repo, &argv(&["cargo test"]), "owner")
            .unwrap();
        assert_eq!(store.confirmed_commands(HERE, &repo).unwrap().len(), 2);
        let elsewhere = store.add_repository(HERE, &at(DEFAULT_PROJECT, "/work/other"), "owner");
        let elsewhere = elsewhere.unwrap().id;
        let there = store.confirmed_commands(HERE, &elsewhere).unwrap();
        assert!(there.is_empty());
        store.withdraw_command(HERE, &repo, &first.id).unwrap();
        let left = store.confirmed_commands(HERE, &repo).unwrap();
        assert_eq!(left[0].argv, ["cargo test"]);
        assert!(store.withdraw_command(HERE, &repo, &first.id).is_err());
    }

    #[test]
    fn a_command_that_does_not_show_as_it_runs_is_refused() {
        let (_dir, store) = store();
        let repo = store.add_repository(HERE, &at(DEFAULT_PROJECT, "/work/tool"), "owner");
        let repo = repo.unwrap().id;
        let long = "a".repeat(MAX_ARGUMENT_CHARS + 1);
        for parts in [
            vec![],
            vec![""],
            vec![" "],
            vec!["npm", "a\nb"],
            vec!["npm", "a\tb"],
            vec!["npm", "a\u{a0}b"],
            vec!["npm", "a\u{200b}b"],
            vec!["npm\u{202e}", "test"],
            vec!["npm", "a\0"],
            vec!["npm", &long],
            vec!["npm"; MAX_ARGUMENTS + 1],
        ] {
            let refused = store.confirm_command(HERE, &repo, &argv(&parts), "owner");
            assert!(matches!(refused, Err(Error::Invalid(_))), "{parts:?}");
        }
        assert!(store.confirmed_commands(HERE, &repo).unwrap().is_empty());
    }

    #[test]
    fn a_path_or_branch_with_hidden_characters_is_refused() {
        let (_dir, store) = store();
        let mut branch = at(DEFAULT_PROJECT, "/work/tool");
        branch.main_branch = "ma\u{200b}in".into();
        for new in [at(DEFAULT_PROJECT, "/work/\u{202e}tool"), branch] {
            let refused = store.add_repository(HERE, &new, "owner");
            assert!(matches!(refused, Err(Error::Invalid(_))));
        }
    }

    #[test]
    fn another_workspace_and_a_deleted_or_archived_project_give_nothing_new() {
        let (_dir, store) = store();
        let project = project(&store);
        let repo = store.add_repository(HERE, &at(&project, "/work/tool"), "owner");
        let repo = repo.unwrap().id;
        let run = argv(&["cargo", "test"]);
        assert!(store.repository("far", &repo).is_err());
        assert!(store.repositories("far", &project).unwrap().is_empty());
        assert!(store.confirm_command("far", &repo, &run, "x").is_err());
        assert!(store.confirmed_commands("far", &repo).is_err());
        assert!(store.remove_repository("far", &repo).is_err());
        assert!(
            store
                .add_repository("far", &at(&project, "/x"), "x")
                .is_err()
        );
        let archived = ProjectChange {
            status: Some(ProjectStatus::Archived),
            ..ProjectChange::default()
        };
        store.update_project(HERE, &project, &archived).unwrap();
        assert!(store.confirm_command(HERE, &repo, &run, "owner").is_err());
        assert!(
            store
                .add_repository(HERE, &at(&project, "/x"), "x")
                .is_err()
        );
        let restored = ProjectChange {
            status: Some(ProjectStatus::Active),
            ..ProjectChange::default()
        };
        store.update_project(HERE, &project, &restored).unwrap();
        store.confirm_command(HERE, &repo, &run, "owner").unwrap();
        store.delete_project(HERE, &project).unwrap();
        assert!(store.repository(HERE, &repo).is_err());
        assert!(store.repositories(HERE, &project).unwrap().is_empty());
        assert!(store.confirmed_commands(HERE, &repo).is_err());
        for table in ["repositories", "repository_commands"] {
            let count = format!("SELECT count(*) FROM {table}");
            let rows: i64 = store.read().query_row(&count, [], |r| r.get(0)).unwrap();
            assert_eq!(rows, 0, "{table}");
        }
    }
}
