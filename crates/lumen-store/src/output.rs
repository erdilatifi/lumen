use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::conversation::stored_names;
use crate::meta::{Store, collect, db};
use crate::new_id;
use crate::workspace::checked_name;

const OUTPUT_SQL: &str =
    "SELECT o.id, o.workspace_id, o.project_id, o.conversation_id, o.kind, o.title,
    o.current_version_id, o.created_by, o.created_at, o.updated_at
    FROM outputs o JOIN projects p ON p.id = o.project_id
    WHERE o.workspace_id = ?1 AND o.deleted_at IS NULL AND p.deleted_at IS NULL";

stored_names!(OutputKind {
    Document = "document",
    Table = "table",
    Checklist = "checklist",
    Code = "code"
});
stored_names!(MadeBy { User = "user", Model = "model" });
stored_names!(OutputCheck {
    NotChecked = "not_checked",
    PartlyChecked = "partly_checked",
    Checked = "checked"
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Output {
    pub id: String,
    pub workspace_id: String,
    pub project_id: String,
    pub conversation_id: Option<String>,
    pub kind: OutputKind,
    pub title: String,
    pub current_version_id: String,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct OutputVersion {
    pub id: String,
    pub output_id: String,
    pub number: u32,
    pub made_by: MadeBy,
    pub message_id: Option<String>,
    pub checked: OutputCheck,
    pub llm_policy: LlmPolicy,
    pub created_by: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct NewOutput {
    pub project_id: String,
    pub conversation_id: Option<String>,
    pub kind: OutputKind,
    pub title: String,
    pub first: NewVersion,
}

#[derive(Debug, Clone, Default)]
pub struct NewVersion {
    pub content: String,
    pub made_by: MadeBy,
    pub message_id: Option<String>,
    pub checked: OutputCheck,
    pub llm_policy: Option<LlmPolicy>,
    pub after: Option<String>,
}

fn without_ticks(text: &str) -> String {
    text.replace("- [x]", "- [ ]")
        .replace("- [X]", "- [ ]")
        .replace("* [x]", "* [ ]")
        .replace("* [X]", "* [ ]")
}

impl NewVersion {
    fn edited_from(&self, before: &Self, kind: OutputKind) -> Self {
        let same = self.content == before.content
            || (kind == OutputKind::Checklist
                && without_ticks(&self.content) == without_ticks(&before.content));
        let checked = if same {
            before.checked
        } else {
            OutputCheck::NotChecked
        };
        Self {
            checked,
            llm_policy: before.llm_policy,
            ..self.clone()
        }
    }
}

fn stored_policy(name: Option<String>) -> Option<LlmPolicy> {
    name.map(|name| LlmPolicy::parse(&name))
}

fn output_row(r: &Row) -> rusqlite::Result<Output> {
    Ok(Output {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        project_id: r.get(2)?,
        conversation_id: r.get(3)?,
        kind: OutputKind::parse(&r.get::<_, String>(4)?)?,
        title: r.get(5)?,
        current_version_id: r.get(6)?,
        created_by: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

fn version_row(r: &Row) -> rusqlite::Result<OutputVersion> {
    Ok(OutputVersion {
        id: r.get(0)?,
        output_id: r.get(1)?,
        number: r.get(2)?,
        made_by: MadeBy::parse(&r.get::<_, String>(3)?)?,
        message_id: r.get(4)?,
        checked: OutputCheck::parse(&r.get::<_, String>(5)?)?,
        llm_policy: stored_policy(r.get(6)?).unwrap_or(LlmPolicy::NoLlm),
        created_by: r.get(7)?,
        created_at: r.get(8)?,
    })
}

fn find_output(conn: &Connection, workspace: &str, id: &str) -> Result<Option<Output>> {
    conn.query_row(
        &format!("{OUTPUT_SQL} AND o.id = ?2"),
        [workspace, id],
        output_row,
    )
    .optional()
    .map_err(db)
}

fn need_output(conn: &Connection, workspace: &str, id: &str) -> Result<Output> {
    find_output(conn, workspace, id)?.ok_or_else(|| Error::NotFound(format!("output '{id}'")))
}

fn need_conversation(conn: &Connection, workspace: &str, project: &str, id: &str) -> Result<()> {
    conn.query_row(
        "SELECT 1 FROM conversations
         WHERE workspace_id = ?1 AND project_id = ?2 AND id = ?3 AND deleted_at IS NULL",
        [workspace, project, id],
        |_| Ok(()),
    )
    .optional()
    .map_err(db)?
    .ok_or_else(|| Error::NotFound(format!("conversation '{id}'")))
}

fn need_message(
    conn: &Connection,
    workspace: &str,
    project: &str,
    conversation: Option<&str>,
    id: &str,
) -> Result<()> {
    conn.query_row(
        "SELECT 1 FROM messages m JOIN conversations c ON c.id = m.conversation_id
         WHERE m.workspace_id = ?1 AND c.project_id = ?2 AND m.id = ?3 AND c.deleted_at IS NULL
         AND (?4 IS NULL OR c.id = ?4)",
        params![workspace, project, id, conversation],
        |_| Ok(()),
    )
    .optional()
    .map_err(db)?
    .ok_or_else(|| Error::NotFound(format!("message '{id}'")))
}

fn stored_version(conn: &Connection, output: &str, version: &str) -> Result<Option<NewVersion>> {
    conn.query_row(
        "SELECT content, made_by, message_id, checked, llm_policy FROM output_versions WHERE output_id = ?1 AND id = ?2",
        [output, version],
        |r| {
            Ok(NewVersion {
                content: r.get(0)?,
                made_by: MadeBy::parse(&r.get::<_, String>(1)?)?,
                message_id: r.get(2)?,
                checked: OutputCheck::parse(&r.get::<_, String>(3)?)?,
                llm_policy: stored_policy(r.get(4)?),
                after: None,
            })
        },
    )
    .optional()
    .map_err(db)
}

fn need_version(conn: &Connection, output: &str, version: &str) -> Result<NewVersion> {
    stored_version(conn, output, version)?
        .ok_or_else(|| Error::NotFound(format!("version '{version}'")))
}

fn insert_version(
    conn: &Connection,
    id: &str,
    output: &str,
    new: &NewVersion,
    created_by: &str,
    now: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO output_versions (id, output_id, number, content, made_by, message_id, checked, llm_policy,
         created_by, created_at)
         SELECT ?1, ?2, COALESCE(MAX(number), 0) + 1, ?3, ?4, ?5, ?6, ?7, ?8, ?9
         FROM output_versions WHERE output_id = ?2",
        params![
            id,
            output,
            new.content,
            new.made_by.as_str(),
            new.message_id,
            new.checked.as_str(),
            new.llm_policy.map(LlmPolicy::as_str),
            created_by,
            now
        ],
    )
    .map_err(db)?;
    Ok(())
}

pub(crate) fn append(
    conn: &Connection,
    workspace: &str,
    output: &str,
    new: &NewVersion,
    created_by: &str,
) -> Result<Output> {
    let version = new_id();
    let now = now_ms();
    insert_version(conn, &version, output, new, created_by, now)?;
    conn.execute(
        "UPDATE outputs SET current_version_id = ?3, updated_at = ?4 WHERE workspace_id = ?1 AND id = ?2",
        params![workspace, output, version, now],
    )
    .map_err(db)?;
    need_output(conn, workspace, output)
}

fn saved_from(
    conn: &Connection,
    workspace: &str,
    new: &NewOutput,
    created_by: &str,
) -> Result<Option<String>> {
    let Some(message) = &new.first.message_id else {
        return Ok(None);
    };
    conn.query_row(
        "SELECT o.id FROM outputs o JOIN output_versions v ON v.output_id = o.id AND v.number = 1
         WHERE o.workspace_id = ?1 AND o.project_id = ?2 AND o.kind = ?3 AND o.created_by = ?4
         AND v.message_id = ?5 AND o.deleted_at IS NULL",
        params![
            workspace,
            new.project_id,
            new.kind.as_str(),
            created_by,
            message
        ],
        |r| r.get(0),
    )
    .optional()
    .map_err(db)
}

pub(crate) fn insert_output(
    conn: &Connection,
    workspace: &str,
    new: &NewOutput,
    title: &str,
    created_by: &str,
) -> Result<String> {
    let (id, version) = (new_id(), new_id());
    let now = now_ms();
    let project = &new.project_id;
    let added = conn
        .execute(
            "INSERT INTO outputs (id, workspace_id, project_id, conversation_id, kind, title,
             current_version_id, created_by, created_at, updated_at)
             SELECT ?1, workspace_id, id, ?4, ?5, ?6, ?7, ?8, ?9, ?9 FROM projects
             WHERE workspace_id = ?2 AND id = ?3 AND deleted_at IS NULL",
            params![
                id,
                workspace,
                project,
                new.conversation_id,
                new.kind.as_str(),
                title,
                version,
                created_by,
                now
            ],
        )
        .map_err(db)?;
    if added == 0 {
        return Err(Error::NotFound(format!("project '{project}'")));
    }
    insert_version(conn, &version, &id, &new.first, created_by, now)?;
    Ok(id)
}

impl Store {
    pub fn create_output(
        &self,
        workspace: &str,
        new: &NewOutput,
        created_by: &str,
    ) -> Result<Output> {
        let title = checked_name(&new.title)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let project = &new.project_id;
        if let Some(conversation) = &new.conversation_id {
            need_conversation(&tx, workspace, project, conversation)?;
        }
        if let Some(message) = &new.first.message_id {
            need_message(
                &tx,
                workspace,
                project,
                new.conversation_id.as_deref(),
                message,
            )?;
        }
        if let Some(id) = saved_from(&tx, workspace, new, created_by)? {
            return need_output(&tx, workspace, &id);
        }
        let id = insert_output(&tx, workspace, new, title, created_by)?;
        let made = need_output(&tx, workspace, &id)?;
        tx.commit().map_err(db)?;
        Ok(made)
    }

    pub fn add_output_version(
        &self,
        workspace: &str,
        output: &str,
        new: &NewVersion,
        created_by: &str,
    ) -> Result<Output> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let found = need_output(&tx, workspace, output)?;
        if new.message_id.is_some() {
            let current = need_version(&tx, output, &found.current_version_id)?;
            if current.message_id == new.message_id && current.content == new.content {
                return Ok(found);
            }
        }
        if let Some(after) = &new.after
            && *after != found.current_version_id
        {
            return Err(Error::Conflict(
                "a newer version was added in the meantime".into(),
            ));
        }
        if let Some(message) = &new.message_id {
            need_message(&tx, workspace, &found.project_id, None, message)?;
        }
        let changed = match new.made_by {
            MadeBy::Model => {
                let mut new = new.clone();
                if new.message_id.is_some() {
                    let before = need_version(&tx, output, &found.current_version_id)?;
                    new.llm_policy = match (new.llm_policy, before.llm_policy) {
                        (Some(one), Some(other)) => Some(one.strictest(other)),
                        (one, other) => one.and(other),
                    };
                }
                append(&tx, workspace, output, &new, created_by)?
            }
            MadeBy::User => {
                let before = need_version(&tx, output, &found.current_version_id)?;
                let edited = new.edited_from(&before, found.kind);
                append(&tx, workspace, output, &edited, created_by)?
            }
        };
        tx.commit().map_err(db)?;
        Ok(changed)
    }

    pub fn restore_output_version(
        &self,
        workspace: &str,
        output: &str,
        version: &str,
        created_by: &str,
    ) -> Result<Output> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        if need_output(&tx, workspace, output)?.current_version_id == version {
            return Err(Error::Invalid(
                "this version is already the current one".into(),
            ));
        }
        let again = need_version(&tx, output, version)?;
        let changed = append(&tx, workspace, output, &again, created_by)?;
        tx.execute(
            "UPDATE output_versions SET restored_from = ?2 WHERE id = ?1",
            [changed.current_version_id.as_str(), version],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(changed)
    }

    pub fn output(&self, workspace: &str, id: &str) -> Result<Option<Output>> {
        find_output(&self.read(), workspace, id)
    }

    pub fn outputs(
        &self,
        workspace: &str,
        project: &str,
        conversation: Option<&str>,
    ) -> Result<Vec<Output>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{OUTPUT_SQL} AND o.project_id = ?2 AND (?3 IS NULL OR o.conversation_id = ?3)
                 ORDER BY o.updated_at DESC, o.id DESC"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(params![workspace, project, conversation], output_row)
                .map_err(db)?,
        )
    }

    pub fn output_versions(&self, workspace: &str, output: &str) -> Result<Vec<OutputVersion>> {
        let conn = self.read();
        need_output(&conn, workspace, output)?;
        let mut stmt = conn
            .prepare(
                "SELECT id, output_id, number, made_by, message_id, checked, llm_policy, created_by, created_at
                 FROM output_versions WHERE output_id = ?1 ORDER BY number",
            )
            .map_err(db)?;
        collect(stmt.query_map([output], version_row).map_err(db)?)
    }

    pub fn output_text(
        &self,
        workspace: &str,
        output: &str,
        version: &str,
    ) -> Result<Option<String>> {
        let conn = self.read();
        need_output(&conn, workspace, output)?;
        Ok(stored_version(&conn, output, version)?.map(|found| found.content))
    }

    pub fn delete_output(&self, workspace: &str, id: &str) -> Result<()> {
        let conn = self.write();
        need_output(&conn, workspace, id)?;
        conn.execute(
            "UPDATE outputs SET deleted_at = ?3, updated_at = ?3 WHERE workspace_id = ?1 AND id = ?2",
            params![workspace, id, now_ms()],
        )
        .map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::{assert_rows_kept, dump, older_database};
    use crate::{DEFAULT_PROJECT, LOCAL_WORKSPACE, NewMessage, NewProject};
    use std::path::Path;

    const HERE: &str = LOCAL_WORKSPACE;

    fn store(dir: &Path) -> Store {
        Store::open(&dir.join("lumen.db")).unwrap()
    }

    fn text(content: &str) -> NewVersion {
        NewVersion {
            content: content.into(),
            ..NewVersion::default()
        }
    }

    fn plan(project: &str) -> NewOutput {
        NewOutput {
            project_id: project.into(),
            title: " Plan ".into(),
            first: text("one"),
            ..NewOutput::default()
        }
    }

    fn make(s: &Store, new: &NewOutput) -> Output {
        s.create_output(HERE, new, "owner").unwrap()
    }

    fn texts(s: &Store, output: &str) -> Vec<(u32, String)> {
        s.output_versions(HERE, output)
            .unwrap()
            .into_iter()
            .map(|v| {
                let text = s.output_text(HERE, output, &v.id).unwrap().unwrap();
                (v.number, text)
            })
            .collect()
    }

    fn project(s: &Store, workspace: &str) -> String {
        let new = NewProject {
            name: "p".into(),
            ..NewProject::default()
        };
        s.create_project(workspace, &new, "owner").unwrap().id
    }

    fn message(s: &Store, workspace: &str, project: &str) -> (String, String) {
        let chat = s
            .create_conversation(workspace, project, "", "owner")
            .unwrap()
            .id;
        let said = s
            .add_message(workspace, &chat, &NewMessage::default(), "owner")
            .unwrap()
            .id;
        (chat, said)
    }

    fn add_workspace(s: &Store) {
        s.write()
            .execute_batch(
                "INSERT INTO workspaces (id, name, created_by, created_at, updated_at)
                 VALUES ('far', 'Far', 'owner', 1, 1)",
            )
            .unwrap();
    }

    fn not_found<T: std::fmt::Debug>(result: Result<T>) {
        assert!(matches!(result, Err(Error::NotFound(_))), "{result:?}");
    }

    #[test]
    fn an_output_and_all_its_versions_are_there_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let (chat, said) = message(&s, HERE, DEFAULT_PROJECT);
        for kind in [
            OutputKind::Document,
            OutputKind::Table,
            OutputKind::Checklist,
            OutputKind::Code,
        ] {
            let made = make(
                &s,
                &NewOutput {
                    kind,
                    conversation_id: Some(chat.clone()),
                    ..plan(DEFAULT_PROJECT)
                },
            );
            assert_eq!(made.kind, kind);
        }
        let made = make(&s, &plan(DEFAULT_PROJECT));
        assert_eq!(made.title, "Plan");
        assert_eq!(made.created_by, "owner");
        let by_model = NewVersion {
            made_by: MadeBy::Model,
            message_id: Some(said.clone()),
            ..text("two")
        };
        let changed = s
            .add_output_version(HERE, &made.id, &by_model, "key:7")
            .unwrap();
        drop(s);
        let s = store(dir.path());
        assert_eq!(s.output(HERE, &made.id).unwrap(), Some(changed.clone()));
        let versions = s.output_versions(HERE, &made.id).unwrap();
        assert_eq!(versions[0].id, made.current_version_id);
        assert_eq!(versions[0].made_by, MadeBy::User);
        assert_eq!(versions[1].id, changed.current_version_id);
        assert_eq!(versions[1].made_by, MadeBy::Model);
        assert_eq!(versions[1].message_id, Some(said));
        assert_eq!(versions[0].created_by, "owner");
        assert_eq!(versions[1].created_by, "key:7");
        assert_eq!(texts(&s, &made.id), [(1, "one".into()), (2, "two".into())]);
        assert_eq!(s.outputs(HERE, DEFAULT_PROJECT, None).unwrap().len(), 5);
        assert_eq!(
            s.outputs(HERE, DEFAULT_PROJECT, Some(&chat)).unwrap().len(),
            4
        );
    }

    #[test]
    fn restoring_adds_a_version_and_overwrites_none() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let made = make(&s, &plan(DEFAULT_PROJECT));
        s.add_output_version(HERE, &made.id, &text("two"), "owner")
            .unwrap();
        let before = s.output_versions(HERE, &made.id).unwrap();
        let restored = s
            .restore_output_version(HERE, &made.id, &made.current_version_id, "owner")
            .unwrap();
        let after = s.output_versions(HERE, &made.id).unwrap();
        assert_eq!(after[..2], before);
        assert_eq!(restored.current_version_id, after[2].id);
        assert_eq!(
            texts(&s, &made.id),
            [(1, "one".into()), (2, "two".into()), (3, "one".into())]
        );
        let current = &restored.current_version_id;
        assert!(matches!(
            s.restore_output_version(HERE, &made.id, current, "owner"),
            Err(Error::Invalid(_))
        ));
        let other = make(&s, &plan(DEFAULT_PROJECT));
        not_found(s.restore_output_version(HERE, &made.id, &other.current_version_id, "owner"));
        assert_eq!(
            s.output_text(HERE, &made.id, &other.current_version_id)
                .unwrap(),
            None
        );
        assert_eq!(texts(&s, &made.id).len(), 3);
    }

    #[test]
    fn a_version_made_from_an_older_text_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let made = make(&s, &plan(DEFAULT_PROJECT));
        let after = |version: &str, content| NewVersion {
            after: Some(version.into()),
            ..text(content)
        };
        let first = made.current_version_id;
        let second = s
            .add_output_version(HERE, &made.id, &after(&first, "two"), "owner")
            .unwrap()
            .current_version_id;
        assert!(matches!(
            s.add_output_version(HERE, &made.id, &after(&first, "lost"), "owner"),
            Err(Error::Conflict(_))
        ));
        s.add_output_version(HERE, &made.id, &after(&second, "three"), "owner")
            .unwrap();
        let kept: Vec<String> = texts(&s, &made.id).into_iter().map(|(_, t)| t).collect();
        assert_eq!(kept, ["one", "two", "three"]);
    }

    #[test]
    fn a_restored_version_keeps_its_source_and_names_who_restored_it() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let (_, said) = message(&s, HERE, DEFAULT_PROJECT);
        let first = NewVersion {
            made_by: MadeBy::Model,
            message_id: Some(said.clone()),
            ..text("one")
        };
        let made = make(
            &s,
            &NewOutput {
                first,
                ..plan(DEFAULT_PROJECT)
            },
        );
        s.add_output_version(HERE, &made.id, &text("two"), "owner")
            .unwrap();
        s.restore_output_version(HERE, &made.id, &made.current_version_id, "key:7")
            .unwrap();
        let versions = s.output_versions(HERE, &made.id).unwrap();
        assert_eq!(versions[2].made_by, MadeBy::Model);
        assert_eq!(versions[2].message_id, Some(said));
        assert_eq!(versions[2].created_by, "key:7");
        assert_eq!(versions[0].created_by, "owner");
    }

    #[test]
    fn a_new_output_and_its_first_message_come_from_one_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let (chat, said) = message(&s, HERE, DEFAULT_PROJECT);
        let (_, elsewhere) = message(&s, HERE, DEFAULT_PROJECT);
        let from = |message: &str| NewOutput {
            conversation_id: Some(chat.clone()),
            first: NewVersion {
                message_id: Some(message.into()),
                ..text("one")
            },
            ..plan(DEFAULT_PROJECT)
        };
        not_found(s.create_output(HERE, &from(&elsewhere), "owner"));
        let made = make(&s, &from(&said));
        let later = NewVersion {
            message_id: Some(elsewhere),
            ..text("two")
        };
        s.add_output_version(HERE, &made.id, &later, "owner")
            .unwrap();
    }

    #[test]
    fn a_deleted_conversation_gives_no_new_output_or_version() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let (chat, said) = message(&s, HERE, DEFAULT_PROJECT);
        let made = make(&s, &plan(DEFAULT_PROJECT));
        s.delete_conversation(HERE, &chat).unwrap();
        let said = NewVersion {
            message_id: Some(said),
            ..text("x")
        };
        not_found(s.add_output_version(HERE, &made.id, &said, "owner"));
        let in_deleted = NewOutput {
            conversation_id: Some(chat),
            ..plan(DEFAULT_PROJECT)
        };
        not_found(s.create_output(HERE, &in_deleted, "owner"));
        assert_eq!(s.outputs(HERE, DEFAULT_PROJECT, None).unwrap(), [made]);
    }

    #[test]
    fn the_output_changed_last_comes_first() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let ids = [(); 2].map(|()| make(&s, &plan(DEFAULT_PROJECT)).id);
        for (at, id) in (1..).zip(&ids) {
            s.write()
                .execute(
                    "UPDATE outputs SET updated_at = ?2 WHERE id = ?1",
                    params![id, at],
                )
                .unwrap();
        }
        let listed = || {
            let all = s.outputs(HERE, DEFAULT_PROJECT, None).unwrap();
            all.into_iter().map(|output| output.id).collect::<Vec<_>>()
        };
        assert_eq!(listed(), [ids[1].clone(), ids[0].clone()]);
        s.add_output_version(HERE, &ids[0], &text("two"), "owner")
            .unwrap();
        assert_eq!(listed(), ids);
    }

    #[test]
    fn versions_added_by_two_processes_together_are_all_kept() {
        let dir = tempfile::tempdir().unwrap();
        let first = store(dir.path());
        let second = store(dir.path());
        let made = make(&first, &plan(DEFAULT_PROJECT));
        std::thread::scope(|scope| {
            for s in [&first, &second] {
                scope.spawn(|| {
                    for _ in 0..20 {
                        s.add_output_version(HERE, &made.id, &text("more"), "owner")
                            .unwrap();
                    }
                });
            }
        });
        let versions = first.output_versions(HERE, &made.id).unwrap();
        let numbers: Vec<u32> = versions.iter().map(|v| v.number).collect();
        assert_eq!(numbers, (1..=41).collect::<Vec<_>>());
        let found = second.output(HERE, &made.id).unwrap().unwrap();
        assert_eq!(found.current_version_id, versions[40].id);
    }

    #[test]
    fn another_workspace_sees_and_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        add_workspace(&s);
        let made = make(&s, &plan(DEFAULT_PROJECT));
        s.add_output_version(HERE, &made.id, &text("two"), "owner")
            .unwrap();
        let (id, first) = (&made.id, &made.current_version_id);
        not_found(s.create_output("far", &plan(DEFAULT_PROJECT), "owner"));
        not_found(s.add_output_version("far", id, &text("x"), "owner"));
        not_found(s.restore_output_version("far", id, first, "owner"));
        not_found(s.output_versions("far", id));
        not_found(s.output_text("far", id, first));
        not_found(s.delete_output("far", id));
        assert!(s.output("far", id).unwrap().is_none());
        assert!(s.outputs("far", DEFAULT_PROJECT, None).unwrap().is_empty());
        assert_eq!(texts(&s, id), [(1, "one".into()), (2, "two".into())]);
    }

    #[test]
    fn an_output_names_only_conversations_and_messages_of_its_own_project() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        add_workspace(&s);
        let made = make(&s, &plan(DEFAULT_PROJECT));
        let near = project(&s, HERE);
        let far = project(&s, "far");
        for (chat, said) in [message(&s, HERE, &near), message(&s, "far", &far)] {
            let version = NewVersion {
                message_id: Some(said),
                ..text("x")
            };
            not_found(s.add_output_version(HERE, &made.id, &version, "owner"));
            let refused = NewOutput {
                first: version,
                ..plan(DEFAULT_PROJECT)
            };
            not_found(s.create_output(HERE, &refused, "owner"));
            let refused = NewOutput {
                conversation_id: Some(chat),
                ..plan(DEFAULT_PROJECT)
            };
            not_found(s.create_output(HERE, &refused, "owner"));
        }
        assert_eq!(s.outputs(HERE, DEFAULT_PROJECT, None).unwrap(), [made]);
    }

    #[test]
    fn a_deleted_output_is_hidden_and_a_deleted_conversation_keeps_its_outputs() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let (chat, _) = message(&s, HERE, DEFAULT_PROJECT);
        let gone = make(&s, &plan(DEFAULT_PROJECT));
        let kept = make(
            &s,
            &NewOutput {
                conversation_id: Some(chat.clone()),
                ..plan(DEFAULT_PROJECT)
            },
        );
        let closed = project(&s, HERE);
        let in_closed = make(&s, &plan(&closed));
        s.delete_output(HERE, &gone.id).unwrap();
        s.delete_project(HERE, &closed).unwrap();
        s.delete_conversation(HERE, &chat).unwrap();
        for id in [&gone.id, &in_closed.id] {
            assert!(s.output(HERE, id).unwrap().is_none());
            not_found(s.output_versions(HERE, id));
            not_found(s.add_output_version(HERE, id, &text("x"), "owner"));
            not_found(s.delete_output(HERE, id));
        }
        not_found(s.create_output(HERE, &plan(&closed), "owner"));
        assert!(s.outputs(HERE, &closed, None).unwrap().is_empty());
        assert_eq!(s.outputs(HERE, DEFAULT_PROJECT, None).unwrap(), [kept]);
        let left: i64 = s
            .read()
            .query_row("SELECT COUNT(*) FROM output_versions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 3);
    }

    #[test]
    fn a_title_is_needed_and_has_a_limit() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        for title in [" ".to_owned(), "x".repeat(201)] {
            let new = NewOutput {
                title,
                ..plan(DEFAULT_PROJECT)
            };
            assert!(matches!(
                s.create_output(HERE, &new, "owner"),
                Err(Error::Invalid(_))
            ));
        }
    }

    fn by_model(content: &str, checked: OutputCheck, llm_policy: Option<LlmPolicy>) -> NewVersion {
        NewVersion {
            made_by: MadeBy::Model,
            checked,
            llm_policy,
            ..text(content)
        }
    }

    fn origins(s: &Store, output: &str) -> Vec<(OutputCheck, LlmPolicy)> {
        s.output_versions(HERE, output)
            .unwrap()
            .into_iter()
            .map(|v| (v.checked, v.llm_policy))
            .collect()
    }

    #[test]
    fn the_same_answer_saved_twice_makes_one_output_and_one_version() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let (chat, said) = message(&s, HERE, DEFAULT_PROJECT);
        let from = |content: &str, policy| NewVersion {
            message_id: Some(said.clone()),
            ..by_model(content, OutputCheck::Checked, Some(policy))
        };
        let new = NewOutput {
            conversation_id: Some(chat),
            first: from("one", LlmPolicy::LocalOnly),
            ..plan(DEFAULT_PROJECT)
        };
        let made = make(&s, &new);
        assert_eq!(make(&s, &new).id, made.id);
        assert_eq!(s.outputs(HERE, DEFAULT_PROJECT, None).unwrap().len(), 1);

        for _ in 0..2 {
            let next = from("two", LlmPolicy::RemoteAllowed);
            s.add_output_version(HERE, &made.id, &next, "owner")
                .unwrap();
        }
        let checked = (OutputCheck::Checked, LlmPolicy::LocalOnly);
        assert_eq!(origins(&s, &made.id), [checked, checked]);
    }

    #[test]
    fn ticking_a_box_keeps_the_checked_state_and_changing_its_words_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let new = NewOutput {
            kind: OutputKind::Checklist,
            first: by_model("- [ ] Pay", OutputCheck::Checked, None),
            ..plan(DEFAULT_PROJECT)
        };
        let made = make(&s, &new);
        for content in ["- [x] Pay", "- [x] Pay twice"] {
            let new = NewVersion {
                made_by: MadeBy::User,
                ..text(content)
            };
            s.add_output_version(HERE, &made.id, &new, "owner").unwrap();
        }
        let checked: Vec<OutputCheck> = origins(&s, &made.id).into_iter().map(|o| o.0).collect();
        assert_eq!(
            checked,
            [
                OutputCheck::Checked,
                OutputCheck::Checked,
                OutputCheck::NotChecked
            ]
        );
    }

    #[test]
    fn a_version_keeps_whether_it_was_checked_and_its_strictest_rule() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let made = make(&s, &plan(DEFAULT_PROJECT));
        let told = [
            (OutputCheck::Checked, LlmPolicy::RemoteAllowed),
            (OutputCheck::PartlyChecked, LlmPolicy::AskEachTime),
            (OutputCheck::NotChecked, LlmPolicy::LocalOnly),
            (OutputCheck::Checked, LlmPolicy::NoLlm),
        ];
        for (checked, policy) in told {
            let new = by_model("again", checked, Some(policy));
            s.add_output_version(HERE, &made.id, &new, "owner").unwrap();
        }
        let unknown = by_model("again", OutputCheck::Checked, None);
        s.add_output_version(HERE, &made.id, &unknown, "owner")
            .unwrap();
        let kept = origins(&s, &made.id);
        assert_eq!(kept[0], (OutputCheck::NotChecked, LlmPolicy::NoLlm));
        assert_eq!(kept[1..5], told);
        assert_eq!(kept[5], (OutputCheck::Checked, LlmPolicy::NoLlm));
    }

    #[test]
    fn an_edit_takes_over_the_rule_and_is_no_longer_checked() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let first = by_model(
            "From my files",
            OutputCheck::Checked,
            Some(LlmPolicy::LocalOnly),
        );
        let new = NewOutput {
            first,
            ..plan(DEFAULT_PROJECT)
        };
        let made = make(&s, &new);
        let claims_more = |content| NewVersion {
            made_by: MadeBy::User,
            ..by_model(
                content,
                OutputCheck::Checked,
                Some(LlmPolicy::RemoteAllowed),
            )
        };
        for content in ["From my files", "From my files, edited"] {
            s.add_output_version(HERE, &made.id, &claims_more(content), "owner")
                .unwrap();
        }
        s.restore_output_version(HERE, &made.id, &made.current_version_id, "owner")
            .unwrap();
        let checked = (OutputCheck::Checked, LlmPolicy::LocalOnly);
        let edited = (OutputCheck::NotChecked, LlmPolicy::LocalOnly);
        assert_eq!(origins(&s, &made.id), [checked, checked, edited, checked]);
    }

    #[test]
    fn a_version_from_an_older_database_is_not_checked_and_no_model_may_read_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 27);
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "BEGIN;
                 INSERT INTO outputs (id, workspace_id, project_id, kind, title, current_version_id, created_by, created_at, updated_at)
                 VALUES ('o1', 'local', 'default', 'document', 'Report', 'n1', 'owner', 1, 1);
                 INSERT INTO output_versions (id, output_id, number, content, made_by, created_by, created_at)
                 VALUES ('n1', 'o1', 1, 'Old text', 'model', 'owner', 1);
                 COMMIT;",
            )
            .unwrap();
        let before = dump(&path);
        let s = Store::open(&path).unwrap();
        assert_rows_kept(&path, &before);
        s.add_output_version(HERE, "o1", &text("Old text, edited"), "owner")
            .unwrap();
        let unknown = (OutputCheck::NotChecked, LlmPolicy::NoLlm);
        assert_eq!(origins(&s, "o1"), [unknown, unknown]);
        assert_eq!(texts(&s, "o1")[0], (1, "Old text".into()));
        s.close().unwrap();
        let conn = Connection::open(&path).unwrap();
        for wrong in ["checked = 'yes'", "llm_policy = 'any'"] {
            let sql = format!("UPDATE output_versions SET {wrong}");
            assert!(conn.execute(&sql, []).is_err(), "{wrong}");
        }
    }

    #[test]
    fn an_upgrade_to_outputs_keeps_every_row() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 24);
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "INSERT INTO conversations (id, workspace_id, project_id, created_by, created_at, updated_at)
                 VALUES ('v1', 'local', 'default', 'owner', 1, 1);
                 INSERT INTO messages (id, workspace_id, conversation_id, role, parts, status, created_by, created_at, updated_at)
                 VALUES ('m1', 'local', 'v1', 'user', '[]', 'done', 'owner', 1, 1);",
            )
            .unwrap();
        let before = dump(&path);
        let s = Store::open(&path).unwrap();
        let new = NewOutput {
            conversation_id: Some("v1".into()),
            first: NewVersion {
                message_id: Some("m1".into()),
                ..text("one")
            },
            ..plan(DEFAULT_PROJECT)
        };
        s.delete_output(HERE, &make(&s, &new).id).unwrap();
        s.close().unwrap();
        assert_rows_kept(&path, &before);
        let copies: Vec<_> = std::fs::read_dir(dir.path().join("backups"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(dump(&copies[0]), before);
    }
}
