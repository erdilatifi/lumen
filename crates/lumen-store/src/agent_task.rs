use lumen_core::{Result, now_ms};
use rusqlite::{OptionalExtension, params};

use crate::Store;
use crate::meta::db;
use crate::workspace::need_open_project;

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
}

#[cfg(test)]
mod tests {
    use lumen_core::Error;

    use crate::{
        LOCAL_WORKSPACE as HERE, NewMessage, NewProject, Project, ProjectChange, ProjectStatus,
        Store,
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
