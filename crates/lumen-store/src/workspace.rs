use lumen_core::types::{Collection, IndexInfo, LlmPolicy};
use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::connection;
use crate::erase_project::is_erased;
use crate::meta::{COLLECTION_SQL, Store, collect, collection_row, db, normalize_groups, to_json};
use crate::new_id;
use crate::project_learning::project_scope;

pub const LOCAL_WORKSPACE: &str = "local";
pub const DEFAULT_PROJECT: &str = "default";
const MAX_NAME_CHARS: usize = 200;
pub(crate) const MAX_GOAL_CHARS: usize = 2_000;
pub(crate) const MAX_INSTRUCTIONS_CHARS: usize = 20_000;

const WORKSPACE_SQL: &str = "SELECT id, name, created_by, created_at, updated_at FROM workspaces";
const PROJECT_SQL: &str = "SELECT id, workspace_id, name, goal, instructions, llm_policy, default_connection_id, status,
    created_by, created_at, updated_at, instructions_held, goal_held FROM projects WHERE workspace_id = ?1 AND deleted_at IS NULL";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Active,
    Archived,
}

impl ProjectStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Archived => "archived",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "archived" => Self::Archived,
            _ => Self::Active,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectAccess {
    Read,
    Write,
}

impl ProjectAccess {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "write" => Self::Write,
            _ => Self::Read,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Project {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub goal: String,
    pub instructions: String,
    pub llm_policy: LlmPolicy,
    pub default_connection_id: Option<String>,
    pub status: ProjectStatus,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default)]
    pub instructions_held: bool,
    #[serde(default)]
    pub goal_held: bool,
}

impl Project {
    pub fn accepted_goal(&self) -> &str {
        if self.goal_held { "" } else { self.goal.trim() }
    }

    pub fn accepted_instructions(&self) -> &str {
        if self.instructions_held {
            ""
        } else {
            self.instructions.trim()
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct NewProject {
    pub name: String,
    pub goal: String,
    pub instructions: String,
    pub llm_policy: LlmPolicy,
    pub default_connection_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectChange {
    pub name: Option<String>,
    pub goal: Option<String>,
    pub instructions: Option<String>,
    pub llm_policy: Option<LlmPolicy>,
    pub default_connection_id: Option<Option<String>>,
    pub status: Option<ProjectStatus>,
    pub accept_imported: bool,
}

#[derive(Debug, Clone, Default)]
pub struct NewProjectCollection {
    pub display_name: String,
    pub llm_policy: LlmPolicy,
    pub read_groups: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProjectCollection {
    pub collection: Collection,
    pub display_name: String,
    pub access: ProjectAccess,
    pub llm_policy: LlmPolicy,
}

fn workspace_row(r: &Row) -> rusqlite::Result<Workspace> {
    Ok(Workspace {
        id: r.get(0)?,
        name: r.get(1)?,
        created_by: r.get(2)?,
        created_at: r.get(3)?,
        updated_at: r.get(4)?,
    })
}

fn project_row(r: &Row) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        name: r.get(2)?,
        goal: r.get(3)?,
        instructions: r.get(4)?,
        llm_policy: LlmPolicy::parse(&r.get::<_, String>(5)?),
        default_connection_id: r.get(6)?,
        status: ProjectStatus::parse(&r.get::<_, String>(7)?),
        created_by: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
        instructions_held: r.get(11)?,
        goal_held: r.get(12)?,
    })
}

pub(crate) fn checked_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(Error::Invalid(format!(
            "a name must have 1 to {MAX_NAME_CHARS} characters"
        )));
    }
    Ok(name)
}

pub(crate) fn check_length(field: &str, text: &str, max: usize) -> Result<()> {
    if text.chars().count() > max {
        return Err(Error::Invalid(format!(
            "{field} can have at most {max} characters"
        )));
    }
    Ok(())
}

pub(crate) fn missing_workspace(id: &str) -> Error {
    Error::NotFound(format!("workspace '{id}'"))
}

fn missing_project(id: &str) -> Error {
    Error::NotFound(format!("project '{id}'"))
}

pub(crate) fn find_workspace(conn: &Connection, id: &str) -> Result<Option<Workspace>> {
    conn.query_row(
        &format!("{WORKSPACE_SQL} WHERE id = ?1"),
        [id],
        workspace_row,
    )
    .optional()
    .map_err(db)
}

pub(crate) fn need_workspace(conn: &Connection, id: &str) -> Result<Workspace> {
    find_workspace(conn, id)?.ok_or_else(|| missing_workspace(id))
}

fn find_project(conn: &Connection, workspace: &str, id: &str) -> Result<Option<Project>> {
    conn.query_row(
        &format!("{PROJECT_SQL} AND id = ?2"),
        [workspace, id],
        project_row,
    )
    .optional()
    .map_err(db)
}

pub(crate) fn need_project(conn: &Connection, workspace: &str, id: &str) -> Result<Project> {
    find_project(conn, workspace, id)?.ok_or_else(|| missing_project(id))
}

pub(crate) fn insert_project(
    conn: &Connection,
    workspace: &str,
    name: &str,
    new: &NewProject,
    created_by: &str,
) -> Result<String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO projects (id, workspace_id, name, goal, instructions, llm_policy, default_connection_id,
         created_by, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
        params![
            id,
            workspace,
            name,
            new.goal,
            new.instructions,
            new.llm_policy.as_str(),
            new.default_connection_id,
            created_by,
            now_ms()
        ],
    )
    .map_err(db)?;
    Ok(id)
}

pub(crate) fn insert_project_collection(
    conn: &Connection,
    workspace: &str,
    project: &str,
    display_name: &str,
    llm_policy: LlmPolicy,
    groups: &[String],
) -> Result<String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO collections (id, name, llm_policy, created_at, read_groups, workspace_id, display_name)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            format!("project-{id}"),
            llm_policy.as_str(),
            now_ms(),
            to_json(&groups),
            workspace,
            display_name
        ],
    )
    .map_err(db)?;
    link(conn, project, &id, ProjectAccess::Write)?;
    Ok(id)
}

pub(crate) fn set_project_status(
    conn: &Connection,
    workspace: &str,
    id: &str,
    status: ProjectStatus,
) -> Result<()> {
    conn.execute(
        "UPDATE projects SET status = ?3 WHERE workspace_id = ?1 AND id = ?2",
        params![workspace, id, status.as_str()],
    )
    .map_err(db)?;
    Ok(())
}

pub(crate) fn need_open_project(conn: &Connection, workspace: &str, id: &str) -> Result<Project> {
    let project = need_project(conn, workspace, id)?;
    if project.status == ProjectStatus::Archived {
        return Err(Error::Conflict(format!(
            "project '{id}' is archived; set its status to active first"
        )));
    }
    Ok(project)
}

fn check_connection(conn: &Connection, workspace: &str, id: Option<&str>) -> Result<()> {
    match id {
        Some(id) => connection::need(conn, workspace, id).map(|_| ()),
        None => Ok(()),
    }
}

fn check_not_looser(project: &Project, collection: LlmPolicy) -> Result<()> {
    if collection.strictest(project.llm_policy) != collection {
        return Err(Error::Policy(format!(
            "the collection is {} and its project is {}; a collection may not be looser than its project",
            collection.as_str(),
            project.llm_policy.as_str()
        )));
    }
    Ok(())
}

fn linked(
    conn: &Connection,
    workspace: &str,
    project: &str,
    collection: Option<&str>,
) -> Result<Vec<ProjectCollection>> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT q.*, COALESCE(k.display_name, k.name), l.access, p.llm_policy
             FROM ({COLLECTION_SQL}) q
             JOIN collections k ON k.id = q.id
             JOIN project_collections l ON l.collection_id = k.id
             JOIN projects p ON p.id = l.project_id
             WHERE p.workspace_id = ?1 AND k.workspace_id = ?1 AND p.id = ?2 AND p.deleted_at IS NULL
                 AND (?3 IS NULL OR k.id = ?3)
             ORDER BY k.created_at, k.id"
        ))
        .map_err(db)?;
    let rows = stmt
        .query_map(params![workspace, project, collection], |r| {
            let collection = collection_row(r)?;
            let project_policy = LlmPolicy::parse(&r.get::<_, String>(9)?);
            Ok(ProjectCollection {
                llm_policy: collection.llm_policy.strictest(project_policy),
                collection,
                display_name: r.get(7)?,
                access: ProjectAccess::parse(&r.get::<_, String>(8)?),
            })
        })
        .map_err(db)?;
    collect(rows)
}

pub(crate) fn link(
    conn: &Connection,
    project: &str,
    collection: &str,
    access: ProjectAccess,
) -> Result<()> {
    if is_erased(conn, collection)? {
        return Err(Error::Conflict("the collection is being erased".into()));
    }
    conn.execute(
        "INSERT INTO project_collections (project_id, collection_id, access) VALUES (?1, ?2, ?3)
         ON CONFLICT(project_id, collection_id) DO UPDATE SET access = excluded.access",
        params![project, collection, access.as_str()],
    )
    .map_err(db)?;
    Ok(())
}

impl Store {
    pub fn workspaces(&self) -> Result<Vec<Workspace>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!("{WORKSPACE_SQL} ORDER BY created_at, id"))
            .map_err(db)?;
        collect(stmt.query_map([], workspace_row).map_err(db)?)
    }

    pub fn workspace(&self, id: &str) -> Result<Option<Workspace>> {
        find_workspace(&self.read(), id)
    }

    pub fn rename_workspace(&self, id: &str, name: &str) -> Result<Workspace> {
        let name = checked_name(name)?;
        let conn = self.write();
        conn.execute(
            "UPDATE workspaces SET name = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, name, now_ms()],
        )
        .map_err(db)?;
        find_workspace(&conn, id)?.ok_or_else(|| missing_workspace(id))
    }

    pub fn create_project(
        &self,
        workspace: &str,
        new: &NewProject,
        created_by: &str,
    ) -> Result<Project> {
        let name = checked_name(&new.name)?;
        check_length("goal", &new.goal, MAX_GOAL_CHARS)?;
        check_length("instructions", &new.instructions, MAX_INSTRUCTIONS_CHARS)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        find_workspace(&tx, workspace)?.ok_or_else(|| missing_workspace(workspace))?;
        check_connection(&tx, workspace, new.default_connection_id.as_deref())?;
        let id = insert_project(&tx, workspace, name, new, created_by)?;
        let created = need_project(&tx, workspace, &id)?;
        tx.commit().map_err(db)?;
        Ok(created)
    }

    pub fn project(&self, workspace: &str, id: &str) -> Result<Option<Project>> {
        find_project(&self.read(), workspace, id)
    }

    pub fn active_project(&self, workspace: &str, id: &str) -> Result<Project> {
        need_open_project(&self.read(), workspace, id)
    }

    pub fn projects(&self, workspace: &str) -> Result<Vec<Project>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!("{PROJECT_SQL} ORDER BY created_at, id"))
            .map_err(db)?;
        collect(stmt.query_map([workspace], project_row).map_err(db)?)
    }

    pub fn update_project(
        &self,
        workspace: &str,
        id: &str,
        change: &ProjectChange,
    ) -> Result<Project> {
        let name = change.name.as_deref().map(checked_name).transpose()?;
        check_length(
            "goal",
            change.goal.as_deref().unwrap_or_default(),
            MAX_GOAL_CHARS,
        )?;
        check_length(
            "instructions",
            change.instructions.as_deref().unwrap_or_default(),
            MAX_INSTRUCTIONS_CHARS,
        )?;
        if id == DEFAULT_PROJECT && change.status == Some(ProjectStatus::Archived) {
            return Err(Error::Invalid(
                "the default project cannot be archived".into(),
            ));
        }
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let present = need_project(&tx, workspace, id)?;
        if *change == ProjectChange::default() {
            return Ok(present);
        }
        let connection = change
            .default_connection_id
            .as_ref()
            .unwrap_or(&present.default_connection_id);
        if *connection != present.default_connection_id {
            check_connection(&tx, workspace, connection.as_deref())?;
        }
        tx.execute(
            "UPDATE projects SET name = COALESCE(?3, name), goal = COALESCE(?4, goal),
             instructions = COALESCE(?5, instructions), llm_policy = COALESCE(?6, llm_policy),
             status = COALESCE(?7, status), default_connection_id = ?8, updated_at = ?9,
             instructions_held = instructions_held AND NOT ?10 AND (?5 IS NULL OR ?5 = instructions),
             goal_held = goal_held AND NOT ?10 AND (?4 IS NULL OR ?4 = goal)
             WHERE workspace_id = ?1 AND id = ?2 AND deleted_at IS NULL",
            params![
                workspace,
                id,
                name,
                change.goal,
                change.instructions,
                change.llm_policy.map(LlmPolicy::as_str),
                change.status.map(ProjectStatus::as_str),
                connection,
                now_ms(),
                change.accept_imported
            ],
        )
        .map_err(db)?;
        let changed = need_project(&tx, workspace, id)?;
        tx.commit().map_err(db)?;
        Ok(changed)
    }

    pub fn delete_project(&self, workspace: &str, id: &str) -> Result<()> {
        if id == DEFAULT_PROJECT {
            return Err(Error::Invalid(
                "the default project cannot be deleted".into(),
            ));
        }
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let changed = tx
            .execute(
                "UPDATE projects SET deleted_at = ?3, updated_at = ?3
                 WHERE workspace_id = ?1 AND id = ?2 AND deleted_at IS NULL",
                params![workspace, id, now_ms()],
            )
            .map_err(db)?;
        if changed == 0 {
            return Err(missing_project(id));
        }
        crate::project_ranking::drop_ranking(&tx, id)?;
        for table in ["actions", "agent_tasks", "project_folders"] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE workspace_id = ?1 AND project_id = ?2"),
                [workspace, id],
            )
            .map_err(db)?;
        }
        tx.execute(
            "DELETE FROM learn_events WHERE scope = ?1",
            [project_scope(id)],
        )
        .map_err(db)?;
        tx.execute(
            "DELETE FROM scheduled_tasks WHERE workspace_id = ?1 AND project_id = ?2",
            [workspace, id],
        )
        .map_err(db)?;
        tx.execute(
            "DELETE FROM repository_commands WHERE repository_id IN
             (SELECT id FROM repositories WHERE workspace_id = ?1 AND project_id = ?2)",
            params![workspace, id],
        )
        .map_err(db)?;
        tx.execute(
            "DELETE FROM repositories WHERE workspace_id = ?1 AND project_id = ?2",
            params![workspace, id],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn project_collections(
        &self,
        workspace: &str,
        project: &str,
    ) -> Result<Vec<ProjectCollection>> {
        let conn = self.read();
        need_project(&conn, workspace, project)?;
        linked(&conn, workspace, project, None)
    }

    pub fn create_project_collection(
        &self,
        workspace: &str,
        project: &str,
        new: &NewProjectCollection,
    ) -> Result<ProjectCollection> {
        let display_name = checked_name(&new.display_name)?;
        let groups = normalize_groups(&new.read_groups)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let target = need_open_project(&tx, workspace, project)?;
        check_not_looser(&target, new.llm_policy)?;
        let id = insert_project_collection(
            &tx,
            workspace,
            project,
            display_name,
            new.llm_policy,
            &groups,
        )?;
        let created = linked(&tx, workspace, project, Some(&id))?
            .pop()
            .ok_or_else(|| Error::Storage("collection vanished".into()))?;
        tx.commit().map_err(db)?;
        Ok(created)
    }

    pub fn delete_collection(&self, workspace: &str, id: &str) -> Result<Vec<IndexInfo>> {
        let indexes = self.indexes(id)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let (busy, projects): (bool, i64) = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM jobs WHERE collection_id = k.id AND status IN ('queued', 'running')),
                 (SELECT count(*) FROM project_collections l JOIN projects p ON p.id = l.project_id
                  WHERE l.collection_id = k.id AND p.deleted_at IS NULL)
                 FROM collections k WHERE k.workspace_id = ?1 AND k.id = ?2",
                [workspace, id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db)?
            .ok_or_else(|| Error::NotFound(format!("collection '{id}'")))?;
        if busy {
            return Err(Error::Conflict(
                "files of this collection are being read; try again when that is done".into(),
            ));
        }
        if projects > 1 {
            return Err(Error::Conflict(format!(
                "{projects} projects use this collection; remove it from the others first"
            )));
        }
        tx.execute(
            "UPDATE documents SET removed_at = ?2 WHERE collection_id = ?1 AND removed_at IS NULL",
            params![id, now_ms()],
        )
        .map_err(db)?;
        tx.execute("DELETE FROM collections WHERE id = ?1", [id])
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(indexes)
    }

    pub fn link_collection(
        &self,
        workspace: &str,
        project: &str,
        collection_id: &str,
        access: ProjectAccess,
    ) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let target = need_open_project(&tx, workspace, project)?;
        let policy: String = tx
            .query_row(
                "SELECT llm_policy FROM collections WHERE workspace_id = ?1 AND id = ?2",
                [workspace, collection_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?
            .ok_or_else(|| Error::NotFound(format!("collection '{collection_id}'")))?;
        check_not_looser(&target, LlmPolicy::parse(&policy))?;
        link(&tx, project, collection_id, access)?;
        tx.commit().map_err(db)
    }

    pub fn unlink_collection(
        &self,
        workspace: &str,
        project: &str,
        collection_id: &str,
    ) -> Result<bool> {
        let conn = self.write();
        need_project(&conn, workspace, project)?;
        let removed = conn
            .execute(
                "DELETE FROM project_collections WHERE collection_id = ?3
                 AND project_id IN (SELECT id FROM projects WHERE workspace_id = ?1 AND id = ?2)",
                [workspace, project, collection_id],
            )
            .map_err(db)?;
        Ok(removed > 0)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::meta::{MIGRATIONS, SCHEMA};
    use crate::{ConnectionMethod, NewConnection};
    use rusqlite::types::Value;
    use std::path::{Path, PathBuf};

    pub(crate) type Dump = Vec<(String, String, Vec<Vec<Value>>)>;

    const OLD_ROWS: &str = r#"
        INSERT INTO collections (id, name, llm_policy, default_index_id, created_at, read_groups)
        VALUES ('c1', 'docs', 'remote_allowed', 'i1', 1000, '["hr"]'), ('c2', 'notes', 'local_only', NULL, 2000, '[]');
        INSERT INTO documents (id, collection_id, uri, title, kind, content_hash, text, char_len, updated_at)
        VALUES ('d1', 'c1', 'a.md', 'a', 'markdown', 'h1', 'hello', 5, 7), ('d2', 'c2', 'b.md', 'b', 'markdown', 'h2', 'world', 5, 8);
        INSERT INTO document_revisions (document_id, revision, content_hash, text, char_len, created_at)
        VALUES ('d1', 1, 'h1', 'hello', 5, 7), ('d2', 1, 'h2', 'world', 5, 8);
        INSERT INTO indexes (id, collection_id, chunker, chunker_hash, embedder, backend, dim, status, config, created_at)
        VALUES ('i1', 'c1', 'fixed', 'ch', 'hash-384', 'flat', 384, 'ready', '{}', 1);
        INSERT INTO chunks (index_id, document_id, ordinal, start, "end", heading_path, text, tokens)
        VALUES ('i1', 'd1', 0, 0, 5, '[]', 'hello', 1);
        INSERT INTO traces (id, collection_id, index_id, kind, origin, query, answer, timings, hits, sources, claims, created_at, status)
        VALUES ('t1', 'c1', 'i1', 'answer', 'api', 'q', 'a', '{}', '[]', '[]', '[]', 5, 'verified');
        INSERT INTO feedback (id, trace_id, verdict, created_at) VALUES ('f1', 't1', 'helpful', 6);
        INSERT INTO jobs (id, kind, collection_id, status, created_at, updated_at) VALUES ('j1', 'ingest', 'c1', 'done', 1, 2);
        INSERT INTO eval_sets (id, collection_id, name, created_at) VALUES ('e1', 'c1', 'gold', 1);
        INSERT INTO eval_cases (id, eval_set_id, question, gold_spans, anchors, kind, source, created_at)
        VALUES ('k1', 'e1', 'q', '[]', '[]', 'factual', 'human', 1);
        INSERT INTO api_keys (id, name, prefix, hash, created_at) VALUES ('a1', 'bot', 'lm_a', 'hash', 1);
        INSERT INTO audit_events (at, actor, method, path, status) VALUES (1, 'owner', 'POST', '/v1/query', 200);
    "#;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, s)
    }

    pub(crate) fn older_database(dir: &Path, version: i64) -> PathBuf {
        let path = dir.join("lumen.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        for (_, sql) in MIGRATIONS.iter().filter(|(v, _)| *v <= version) {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", version).unwrap();
        conn.execute_batch(OLD_ROWS).unwrap();
        path
    }

    fn version(path: &Path) -> i64 {
        Connection::open(path)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    }

    fn strings(conn: &Connection, sql: &str) -> Vec<String> {
        conn.prepare(sql)
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|v| v.unwrap())
            .collect()
    }

    fn rows(conn: &Connection, table: &str, columns: &str) -> Vec<Vec<Value>> {
        let mut stmt = conn
            .prepare(&format!("SELECT {columns} FROM \"{table}\" ORDER BY rowid"))
            .unwrap();
        let width = stmt.column_count();
        stmt.query_map([], |r| (0..width).map(|i| r.get(i)).collect())
            .unwrap()
            .map(|row| row.unwrap())
            .collect()
    }

    pub(crate) fn dump(path: &Path) -> Dump {
        let conn = Connection::open(path).unwrap();
        strings(
            &conn,
            "SELECT name FROM pragma_table_list
             WHERE schema = 'main' AND type IN ('table', 'virtual') AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )
        .into_iter()
        .map(|table| {
            let columns = strings(
                &conn,
                &format!("SELECT '\"' || name || '\"' FROM pragma_table_info('{table}')"),
            )
            .join(", ");
            let found = rows(&conn, &table, &columns);
            (table, columns, found)
        })
        .collect()
    }

    pub(crate) fn assert_rows_kept(path: &Path, before: &Dump) {
        let conn = Connection::open(path).unwrap();
        for (table, columns, found) in before {
            assert_eq!(&rows(&conn, table, columns), found, "{table}");
        }
    }

    fn upgraded_from(old: i64) {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), old);
        let before = dump(&path);
        assert!(before.iter().filter(|(_, _, r)| !r.is_empty()).count() >= 12);
        let s = Store::open(&path).unwrap();
        s.close().unwrap();
        drop(s);
        assert_eq!(version(&path), MIGRATIONS[MIGRATIONS.len() - 1].0);
        assert_rows_kept(&path, &before);
        let s = Store::open(&path).unwrap();
        let work = s
            .project_collections(LOCAL_WORKSPACE, DEFAULT_PROJECT)
            .unwrap();
        let shown: Vec<_> = work
            .iter()
            .map(|c| (c.collection.id.as_str(), c.display_name.as_str(), c.access))
            .collect();
        assert_eq!(
            shown,
            [
                ("c1", "docs", ProjectAccess::Write),
                ("c2", "notes", ProjectAccess::Write)
            ]
        );
        assert_eq!(work[0].collection.llm_policy, LlmPolicy::RemoteAllowed);
        assert_eq!(work[0].collection.read_groups, ["hr"]);
        assert_eq!(work[0].collection.document_count, 1);
        assert_eq!(s.projects(LOCAL_WORKSPACE).unwrap()[0].name, "My work");
    }

    #[test]
    fn a_new_database_has_one_workspace_and_an_empty_default_project() {
        let (dir, s) = store();
        let spaces = s.workspaces().unwrap();
        assert_eq!(spaces.len(), 1);
        assert_eq!(spaces[0].id, LOCAL_WORKSPACE);
        assert_eq!(spaces[0].created_by, "owner");
        assert!((now_ms() - spaces[0].created_at).abs() < 600_000);
        let projects = s.projects(LOCAL_WORKSPACE).unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].id, DEFAULT_PROJECT);
        assert_eq!(projects[0].name, "My work");
        assert_eq!(projects[0].status, ProjectStatus::Active);
        assert_eq!(projects[0].llm_policy, LlmPolicy::LocalOnly);
        assert!(
            s.project_collections(LOCAL_WORKSPACE, DEFAULT_PROJECT)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            version(&dir.path().join("lumen.db")),
            MIGRATIONS[MIGRATIONS.len() - 1].0
        );
    }

    #[test]
    fn a_database_from_0009_keeps_every_row_and_shows_its_collections_in_my_work() {
        upgraded_from(9);
    }

    #[test]
    fn a_database_from_0021_keeps_every_row_and_shows_its_collections_in_my_work() {
        upgraded_from(21);
    }

    #[test]
    fn opening_again_keeps_renames_and_removed_links() {
        let (dir, s) = store();
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        s.rename_workspace(LOCAL_WORKSPACE, " Home ").unwrap();
        let change = ProjectChange {
            name: Some("Everything".into()),
            ..ProjectChange::default()
        };
        s.update_project(LOCAL_WORKSPACE, DEFAULT_PROJECT, &change)
            .unwrap();
        assert!(
            s.unlink_collection(LOCAL_WORKSPACE, DEFAULT_PROJECT, &c.id)
                .unwrap()
        );
        drop(s);
        let s = Store::open(&dir.path().join("lumen.db")).unwrap();
        assert_eq!(s.workspace(LOCAL_WORKSPACE).unwrap().unwrap().name, "Home");
        assert_eq!(s.projects(LOCAL_WORKSPACE).unwrap()[0].name, "Everything");
        assert!(
            s.project_collections(LOCAL_WORKSPACE, DEFAULT_PROJECT)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_collection_made_without_a_project_lands_in_my_work_once() {
        let (_d, s) = store();
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        let work = s
            .project_collections(LOCAL_WORKSPACE, DEFAULT_PROJECT)
            .unwrap();
        assert_eq!(work.len(), 1);
        assert_eq!(work[0].access, ProjectAccess::Write);
        s.link_collection(LOCAL_WORKSPACE, DEFAULT_PROJECT, &c.id, ProjectAccess::Read)
            .unwrap();
        s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        let work = s
            .project_collections(LOCAL_WORKSPACE, DEFAULT_PROJECT)
            .unwrap();
        assert_eq!(work.len(), 1);
        assert_eq!(work[0].collection.id, c.id);
        assert_eq!(work[0].display_name, "docs");
        assert_eq!(work[0].access, ProjectAccess::Read);
    }

    #[test]
    fn a_project_is_created_changed_and_deleted_without_its_collections() {
        let (_d, s) = store();
        let new = NewProject {
            name: "  Thesis ".into(),
            goal: "finish".into(),
            instructions: "be brief".into(),
            llm_policy: LlmPolicy::RemoteAllowed,
            default_connection_id: None,
        };
        let made = s.create_project(LOCAL_WORKSPACE, &new, "key:1").unwrap();
        assert_eq!(made.name, "Thesis");
        assert_eq!(made.created_by, "key:1");
        assert_eq!(made.llm_policy, LlmPolicy::RemoteAllowed);
        let c = s
            .create_collection("docs", LlmPolicy::RemoteAllowed)
            .unwrap();
        s.link_collection(LOCAL_WORKSPACE, &made.id, &c.id, ProjectAccess::Read)
            .unwrap();
        let change = ProjectChange {
            goal: Some(String::new()),
            status: Some(ProjectStatus::Archived),
            ..ProjectChange::default()
        };
        let changed = s
            .update_project(LOCAL_WORKSPACE, &made.id, &change)
            .unwrap();
        assert_eq!(changed.goal, "");
        assert_eq!(changed.instructions, "be brief");
        assert_eq!(changed.status, ProjectStatus::Archived);
        s.delete_project(LOCAL_WORKSPACE, &made.id).unwrap();
        assert!(s.project(LOCAL_WORKSPACE, &made.id).unwrap().is_none());
        assert_eq!(s.projects(LOCAL_WORKSPACE).unwrap().len(), 1);
        assert!(s.collection(&c.id).unwrap().is_some());
        for refused in [
            s.delete_project(LOCAL_WORKSPACE, &made.id).err(),
            s.project_collections(LOCAL_WORKSPACE, &made.id).err(),
            s.update_project(LOCAL_WORKSPACE, &made.id, &change).err(),
            s.link_collection(LOCAL_WORKSPACE, &made.id, &c.id, ProjectAccess::Read)
                .err(),
        ] {
            assert!(matches!(refused, Some(Error::NotFound(_))), "{refused:?}");
        }
    }

    #[test]
    fn the_default_project_stays_and_names_are_checked() {
        let (_d, s) = store();
        let archive = ProjectChange {
            status: Some(ProjectStatus::Archived),
            ..ProjectChange::default()
        };
        let named = |name: String| NewProject {
            name,
            ..NewProject::default()
        };
        for refused in [
            s.delete_project(LOCAL_WORKSPACE, DEFAULT_PROJECT).err(),
            s.update_project(LOCAL_WORKSPACE, DEFAULT_PROJECT, &archive)
                .err(),
            s.create_project(LOCAL_WORKSPACE, &named("  ".into()), "owner")
                .err(),
            s.create_project(LOCAL_WORKSPACE, &named("x".repeat(201)), "owner")
                .err(),
            s.rename_workspace(LOCAL_WORKSPACE, "").err(),
        ] {
            assert!(matches!(refused, Some(Error::Invalid(_))), "{refused:?}");
        }
        assert_eq!(s.projects(LOCAL_WORKSPACE).unwrap().len(), 1);
    }

    #[test]
    fn a_collection_made_for_a_project_shows_its_own_name_and_keeps_its_groups() {
        let (_d, s) = store();
        let new = NewProject {
            name: "Thesis".into(),
            ..NewProject::default()
        };
        let a = s.create_project(LOCAL_WORKSPACE, &new, "owner").unwrap();
        let b = s.create_project(LOCAL_WORKSPACE, &new, "owner").unwrap();
        let files = NewProjectCollection {
            display_name: "Files".into(),
            llm_policy: LlmPolicy::NoLlm,
            read_groups: vec!["hr".into()],
        };
        let first = s
            .create_project_collection(LOCAL_WORKSPACE, &a.id, &files)
            .unwrap();
        let second = s
            .create_project_collection(LOCAL_WORKSPACE, &b.id, &files)
            .unwrap();
        assert_eq!(first.display_name, "Files");
        assert_eq!(second.display_name, "Files");
        assert_ne!(first.collection.name, second.collection.name);
        assert_eq!(first.collection.read_groups, ["hr"]);
        assert_eq!(first.collection.llm_policy, LlmPolicy::NoLlm);
        assert_eq!(first.access, ProjectAccess::Write);
        let listed = s.project_collections(LOCAL_WORKSPACE, &a.id).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].collection.id, first.collection.id);
        assert!(
            s.project_collections(LOCAL_WORKSPACE, DEFAULT_PROJECT)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn rows_of_another_workspace_are_never_returned_or_changed() {
        let (_d, s) = store();
        s.write()
            .execute_batch(
                "INSERT INTO workspaces (id, name, created_by, created_at, updated_at) VALUES ('other', 'Other', 'owner', 1, 1);
                 INSERT INTO collections (id, name, created_at, workspace_id) VALUES ('theirs', 'secret', 1, 'other');",
            )
            .unwrap();
        let new = NewProject {
            name: "Theirs".into(),
            ..NewProject::default()
        };
        let theirs = s.create_project("other", &new, "owner").unwrap();
        s.link_collection("other", &theirs.id, "theirs", ProjectAccess::Write)
            .unwrap();
        let mine = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        let connection = NewConnection {
            provider: "ollama".into(),
            method: ConnectionMethod::Local,
            label: "theirs".into(),
            base_url: None,
            model: None,
            secret_ref: None,
        };
        let connection = s.create_connection("other", &connection, "owner").unwrap();
        let connected = ProjectChange {
            default_connection_id: Some(Some(connection.id)),
            ..ProjectChange::default()
        };

        assert!(s.project(LOCAL_WORKSPACE, &theirs.id).unwrap().is_none());
        assert!(s.project("other", DEFAULT_PROJECT).unwrap().is_none());
        let ids = |workspace: &str| -> Vec<String> {
            s.projects(workspace)
                .unwrap()
                .into_iter()
                .map(|p| p.id)
                .collect()
        };
        assert_eq!(ids(LOCAL_WORKSPACE), [DEFAULT_PROJECT]);
        assert_eq!(ids("other"), [theirs.id.as_str()]);

        let change = ProjectChange {
            name: Some("Taken".into()),
            ..ProjectChange::default()
        };
        let read = ProjectAccess::Read;
        let files = NewProjectCollection {
            display_name: "Files".into(),
            ..NewProjectCollection::default()
        };
        for refused in [
            s.update_project(LOCAL_WORKSPACE, &theirs.id, &change).err(),
            s.delete_project(LOCAL_WORKSPACE, &theirs.id).err(),
            s.project_collections(LOCAL_WORKSPACE, &theirs.id).err(),
            s.create_project_collection(LOCAL_WORKSPACE, &theirs.id, &files)
                .err(),
            s.link_collection(LOCAL_WORKSPACE, &theirs.id, &mine.id, read)
                .err(),
            s.link_collection(LOCAL_WORKSPACE, DEFAULT_PROJECT, "theirs", read)
                .err(),
            s.link_collection("other", &theirs.id, &mine.id, read).err(),
            s.unlink_collection(LOCAL_WORKSPACE, &theirs.id, "theirs")
                .err(),
            s.create_project("missing", &new, "owner").err(),
            s.update_project(LOCAL_WORKSPACE, DEFAULT_PROJECT, &connected)
                .err(),
        ] {
            assert!(matches!(refused, Some(Error::NotFound(_))), "{refused:?}");
        }
        assert_eq!(
            s.project("other", &theirs.id).unwrap().unwrap().name,
            "Theirs"
        );
        assert_eq!(s.project_collections("other", &theirs.id).unwrap().len(), 1);
        assert_eq!(s.collections().unwrap().len(), 2);

        s.write()
            .execute(
                "INSERT INTO project_collections (project_id, collection_id, access) VALUES (?1, 'theirs', 'write')",
                [DEFAULT_PROJECT],
            )
            .unwrap();
        let work = s
            .project_collections(LOCAL_WORKSPACE, DEFAULT_PROJECT)
            .unwrap();
        assert_eq!(work.len(), 1);
        assert_eq!(work[0].collection.id, mine.id);
    }
}
