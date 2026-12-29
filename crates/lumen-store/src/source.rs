use std::collections::{BTreeMap, HashMap, HashSet};

use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::conversation::stored_names;
use crate::meta::{Store, collect, db, to_json};
use crate::new_id;

const UNREADABLE_FOLDER: &str = "the folder could not be read";
const FRUITLESS_RUNS: i64 = 3;
const CAN_SYNC: &str =
    "EXISTS (SELECT 1 FROM project_collections l JOIN projects p ON p.id = l.project_id
    WHERE p.workspace_id = s.workspace_id AND l.project_id = s.project_id
    AND l.collection_id = s.collection_id AND l.access = 'write'
    AND p.deleted_at IS NULL)";
const SOURCE_SQL: &str = "SELECT s.id, s.workspace_id, s.project_id, s.collection_id, s.kind, s.location,
    s.include, s.exclude, s.watch, s.status, s.trust, s.last_sync_at, s.created_by, s.created_at, s.updated_at
    FROM sources s JOIN projects p ON p.id = s.project_id WHERE s.workspace_id = ?1 AND p.deleted_at IS NULL";

const ITEM_SQL: &str =
    "SELECT path, document_id, size, modified_at, content_hash, source_date, state, reason
    FROM source_items WHERE source_id = ?1";

stored_names!(SourceKind { Folder = "folder", File = "file", Git = "git", Web = "web" });
stored_names!(SourceStatus {
    Waiting = "waiting",
    Ready = "ready",
    NotReachable = "not_reachable"
});
stored_names!(Trust { Others = "others", Mine = "mine" });
stored_names!(ItemState {
    Ok = "ok",
    Partial = "partial",
    Skipped = "skipped",
    Failed = "failed",
    Removed = "removed",
    Waiting = "waiting"
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub workspace_id: String,
    pub project_id: String,
    pub collection_id: String,
    pub kind: SourceKind,
    pub location: String,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub watch: bool,
    pub status: SourceStatus,
    pub trust: Trust,
    pub last_sync_at: Option<i64>,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct NewSource {
    pub project_id: String,
    pub collection_id: String,
    pub kind: SourceKind,
    pub location: String,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub watch: bool,
    pub trust: Trust,
}

#[derive(Debug, Clone, Default)]
pub struct SourceChange {
    pub include: Option<Vec<String>>,
    pub exclude: Option<Vec<String>>,
    pub watch: Option<bool>,
    pub trust: Option<Trust>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceItem {
    pub path: String,
    pub document_id: Option<String>,
    pub size: Option<i64>,
    pub modified_at: Option<i64>,
    pub content_hash: Option<String>,
    pub source_date: Option<i64>,
    pub state: ItemState,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentSource {
    pub document_id: String,
    pub trust: Trust,
    pub source_date: Option<i64>,
    pub modified_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ItemCounts {
    pub ok: u32,
    pub partial: u32,
    pub skipped: u32,
    pub failed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncRun {
    pub id: String,
    pub source_id: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub added: u32,
    pub changed: u32,
    pub removed: u32,
    pub failed: u32,
}

#[derive(Debug, Clone, Default)]
pub struct SeenFile {
    pub path: String,
    pub uri: String,
    pub size: Option<i64>,
    pub modified_at: Option<i64>,
    pub content_hash: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SourceListing {
    pub files: Vec<SeenFile>,
    pub unreadable_folders: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceChanges {
    pub to_read: Vec<String>,
    pub renamed: Vec<(String, String)>,
    pub removed: Vec<String>,
}

struct OpenRun {
    workspace: String,
    source: String,
    collection: String,
}

fn source_row(r: &Row) -> rusqlite::Result<Source> {
    let rules = |column: usize| -> rusqlite::Result<Vec<String>> {
        serde_json::from_str(&r.get::<_, String>(column)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(
                column,
                rusqlite::types::Type::Text,
                Box::new(e),
            )
        })
    };
    Ok(Source {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        project_id: r.get(2)?,
        collection_id: r.get(3)?,
        kind: SourceKind::parse(&r.get::<_, String>(4)?)?,
        location: r.get(5)?,
        include: rules(6)?,
        exclude: rules(7)?,
        watch: r.get(8)?,
        status: SourceStatus::parse(&r.get::<_, String>(9)?)?,
        trust: Trust::parse(&r.get::<_, String>(10)?)?,
        last_sync_at: r.get(11)?,
        created_by: r.get(12)?,
        created_at: r.get(13)?,
        updated_at: r.get(14)?,
    })
}

fn item_row(r: &Row) -> rusqlite::Result<SourceItem> {
    Ok(SourceItem {
        path: r.get(0)?,
        document_id: r.get(1)?,
        size: r.get(2)?,
        modified_at: r.get(3)?,
        content_hash: r.get(4)?,
        source_date: r.get(5)?,
        state: ItemState::parse(&r.get::<_, String>(6)?)?,
        reason: r.get(7)?,
    })
}

fn run_row(r: &Row) -> rusqlite::Result<SyncRun> {
    Ok(SyncRun {
        id: r.get(0)?,
        source_id: r.get(1)?,
        started_at: r.get(2)?,
        ended_at: r.get(3)?,
        added: r.get(4)?,
        changed: r.get(5)?,
        removed: r.get(6)?,
        failed: r.get(7)?,
    })
}

fn checked_location(kind: SourceKind, location: &str) -> Result<&str> {
    let location = location.trim();
    if location.is_empty() {
        return Err(Error::Invalid("a source needs a location".into()));
    }
    if matches!(kind, SourceKind::Git | SourceKind::Web)
        && let Ok(url) = reqwest::Url::parse(location)
        && (url.password().is_some()
            || (matches!(url.scheme(), "http" | "https") && !url.username().is_empty()))
    {
        return Err(Error::Invalid(
            "the address of a source must not contain a user name or a password".into(),
        ));
    }
    Ok(location)
}

fn drive_key(source: &str) -> String {
    format!("source_drive:{source}")
}

fn removal_key(source: &str) -> String {
    format!("removed_source:{source}")
}

#[derive(Serialize, Deserialize)]
struct Removal {
    collection: String,
    uris: Vec<String>,
}

fn set_removal(conn: &Connection, source: &str, removal: &Removal) -> Result<()> {
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![removal_key(source), to_json(removal)],
    )
    .map_err(db)?;
    Ok(())
}

fn find_source(conn: &Connection, workspace: &str, id: &str) -> Result<Option<Source>> {
    conn.query_row(
        &format!("{SOURCE_SQL} AND s.id = ?2"),
        [workspace, id],
        source_row,
    )
    .optional()
    .map_err(db)
}

fn need_source(conn: &Connection, workspace: &str, id: &str) -> Result<Source> {
    find_source(conn, workspace, id)?.ok_or_else(|| Error::NotFound(format!("source '{id}'")))
}

fn no_write_access(collection: &str, project: &str) -> Error {
    Error::NotFound(format!(
        "collection '{collection}' that project '{project}' can write to"
    ))
}

fn need_write_access(conn: &Connection, source: &Source) -> Result<()> {
    let can_sync: bool = conn
        .query_row(
            &format!("SELECT {CAN_SYNC} FROM sources s WHERE s.workspace_id = ?1 AND s.id = ?2"),
            [&source.workspace_id, &source.id],
            |r| r.get(0),
        )
        .map_err(db)?;
    if !can_sync {
        return Err(no_write_access(&source.collection_id, &source.project_id));
    }
    Ok(())
}

fn need_open_run(conn: &Connection, workspace: &str, run: &str) -> Result<OpenRun> {
    let (open, ended) = conn
        .query_row(
            "SELECT s.id, s.collection_id, r.ended_at IS NOT NULL FROM sync_runs r
             JOIN sources s ON s.id = r.source_id WHERE s.workspace_id = ?1 AND r.id = ?2",
            [workspace, run],
            |r| {
                let open = OpenRun {
                    workspace: workspace.into(),
                    source: r.get(0)?,
                    collection: r.get(1)?,
                };
                Ok((open, r.get::<_, bool>(2)?))
            },
        )
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::NotFound(format!("sync '{run}'")))?;
    if ended {
        return Err(Error::Invalid(format!("sync '{run}' has ended")));
    }
    need_write_access(conn, &need_source(conn, workspace, &open.source)?)?;
    Ok(open)
}

fn items(conn: &Connection, source: &str) -> Result<Vec<SourceItem>> {
    let mut stmt = conn
        .prepare(&format!("{ITEM_SQL} ORDER BY path"))
        .map_err(db)?;
    collect(stmt.query_map([source], item_row).map_err(db)?)
}

fn held_elsewhere(conn: &Connection, document: &str, source: &str, path: &str) -> Result<bool> {
    conn.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM source_items i JOIN sources s ON s.id = i.source_id
             WHERE i.document_id = ?1 AND i.state <> 'removed' AND NOT (i.source_id = ?2 AND i.path = ?3)
             AND s.workspace_id = (SELECT k.workspace_id FROM documents d
                 JOIN collections k ON k.id = d.collection_id WHERE d.id = ?1)
             AND {CAN_SYNC})"
        ),
        [document, source, path],
        |r| r.get(0),
    )
    .map_err(db)
}

fn paths_of_removed_documents(conn: &Connection, source: &str) -> Result<HashSet<String>> {
    let mut stmt = conn
        .prepare(
            "SELECT i.path FROM source_items i JOIN documents d ON d.id = i.document_id
             WHERE i.source_id = ?1 AND d.removed_at IS NOT NULL",
        )
        .map_err(db)?;
    stmt.query_map([source], |r| r.get(0))
        .map_err(db)?
        .collect::<rusqlite::Result<_>>()
        .map_err(db)
}

fn is_removed(conn: &Connection, document: &str) -> Result<bool> {
    conn.query_row(
        "SELECT removed_at IS NOT NULL FROM documents WHERE id = ?1",
        [document],
        |r| r.get(0),
    )
    .map_err(db)
}

fn expect_file(conn: &Connection, run: &OpenRun, file: &SeenFile) -> Result<()> {
    conn.execute(
        "INSERT INTO source_items (source_id, path, uri, document_id, size, modified_at, state)
         VALUES (?1, ?2, ?3, (SELECT id FROM documents WHERE collection_id = ?4 AND uri = ?3), ?5, ?6, 'waiting')
         ON CONFLICT(source_id, path) DO UPDATE SET uri = excluded.uri,
         document_id = COALESCE(document_id, excluded.document_id),
         state = CASE state WHEN 'removed' THEN 'waiting' ELSE state END",
        params![
            run.source,
            file.path,
            file.uri,
            run.collection,
            file.size,
            file.modified_at
        ],
    )
    .map_err(db)?;
    Ok(())
}

pub(crate) fn remove_document(conn: &Connection, document: &str, now: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO chunk_revisions (pk, index_id, document_id, revision, ordinal, start, \"end\", heading_path, text, tokens)
         SELECT pk, index_id, document_id, revision, ordinal, start, \"end\", heading_path, text, tokens FROM chunks
         WHERE document_id = ?1",
        [document],
    )
    .map_err(db)?;
    conn.execute("DELETE FROM chunks WHERE document_id = ?1", [document])
        .map_err(db)?;
    conn.execute(
        "UPDATE documents SET removed_at = ?2 WHERE id = ?1 AND removed_at IS NULL",
        params![document, now],
    )
    .map_err(db)?;
    Ok(())
}

fn documents_of(conn: &Connection, source: &str) -> Result<Vec<String>> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT document_id FROM source_items
             WHERE source_id = ?1 AND document_id IS NOT NULL AND state <> 'removed'",
        )
        .map_err(db)?;
    collect(stmt.query_map([source], |r| r.get(0)).map_err(db)?)
}

fn remove_unheld(conn: &Connection, documents: &[String]) -> Result<()> {
    let now = now_ms();
    for document in documents {
        let held: bool = conn
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM source_items WHERE document_id = ?1 AND state <> 'removed')",
                [document],
                |r| r.get(0),
            )
            .map_err(db)?;
        if !held {
            remove_document(conn, document, now)?;
        }
    }
    Ok(())
}

fn last_part(uri: &str) -> &str {
    uri.rsplit('/').next().unwrap_or(uri)
}

fn move_document(
    conn: &Connection,
    run: &OpenRun,
    item: &SourceItem,
    file: &SeenFile,
) -> Result<bool> {
    let Some(document) = &item.document_id else {
        return Ok(true);
    };
    let taken: bool = conn
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM documents WHERE collection_id = ?1 AND uri = ?2 AND id <> ?3)",
            [&run.collection, &file.uri, document],
            |r| r.get(0),
        )
        .map_err(db)?;
    if taken || held_elsewhere(conn, document, &run.source, &item.path)? {
        return Ok(false);
    }
    let (uri, title): (String, String) = conn
        .query_row(
            "SELECT uri, title FROM documents WHERE id = ?1",
            [document],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(db)?;
    let title = if title == last_part(&uri) {
        last_part(&file.uri)
    } else {
        &title
    };
    conn.execute(
        "UPDATE documents SET uri = ?2, title = ?3 WHERE id = ?1",
        [document, &file.uri, title],
    )
    .map_err(db)?;
    conn.execute(
        "UPDATE source_items SET document_id = ?1 WHERE uri = ?2 AND document_id IS NULL AND state <> 'removed'
         AND source_id IN (SELECT id FROM sources WHERE workspace_id = ?3 AND collection_id = ?4)",
        [document, &file.uri, &run.workspace, &run.collection],
    )
    .map_err(db)?;
    Ok(true)
}

fn move_item(conn: &Connection, source: &str, from: &str, file: &SeenFile) -> Result<()> {
    conn.execute(
        "DELETE FROM source_items WHERE source_id = ?1 AND path = ?2",
        [source, &file.path],
    )
    .map_err(db)?;
    conn.execute(
        "UPDATE source_items SET path = ?3, size = ?4, modified_at = ?5 WHERE source_id = ?1 AND path = ?2",
        params![source, from, file.path, file.size, file.modified_at],
    )
    .map_err(db)?;
    Ok(())
}

fn inside(path: &str, folder: &str) -> bool {
    fn parts(path: &str) -> impl Iterator<Item = &str> {
        path.split('/').filter(|p| !matches!(*p, "" | "."))
    }
    let mut path = parts(path);
    parts(folder).all(|part| path.next() == Some(part)) && path.next().is_some()
}

fn is_current(item: &SourceItem, file: &SeenFile) -> bool {
    item.state == ItemState::Ok
        && file.content_hash.is_some()
        && item.content_hash == file.content_hash
}

impl Store {
    pub fn create_source(
        &self,
        workspace: &str,
        new: &NewSource,
        created_by: &str,
    ) -> Result<Source> {
        let location = checked_location(new.kind, &new.location)?;
        let conn = self.write();
        let id = new_id();
        let added = conn
            .execute(
                "INSERT INTO sources (id, workspace_id, project_id, collection_id, kind, location, include, exclude,
                 watch, trust, created_by, created_at, updated_at)
                 SELECT ?1, p.workspace_id, p.id, k.id, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12
                 FROM projects p JOIN project_collections l ON l.project_id = p.id
                 JOIN collections k ON k.id = l.collection_id
                 WHERE p.workspace_id = ?2 AND k.workspace_id = ?2 AND p.id = ?3 AND k.id = ?4
                 AND l.access = 'write' AND p.deleted_at IS NULL",
                params![
                    id,
                    workspace,
                    new.project_id,
                    new.collection_id,
                    new.kind.as_str(),
                    location,
                    to_json(&new.include),
                    to_json(&new.exclude),
                    new.watch,
                    new.trust.as_str(),
                    created_by,
                    now_ms()
                ],
            )
            .map_err(db)?;
        if added == 0 {
            return Err(no_write_access(&new.collection_id, &new.project_id));
        }
        need_source(&conn, workspace, &id)
    }

    pub fn source(&self, workspace: &str, id: &str) -> Result<Option<Source>> {
        find_source(&self.read(), workspace, id)
    }

    pub fn sources(&self, workspace: &str, project: &str) -> Result<Vec<Source>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{SOURCE_SQL} AND s.project_id = ?2 ORDER BY s.created_at, s.id"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map([workspace, project], source_row)
                .map_err(db)?,
        )
    }

    pub fn document_sources(
        &self,
        workspace: &str,
        documents: &[String],
    ) -> Result<Vec<DocumentSource>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT i.document_id, MAX(s.trust = 'others'), MAX(i.source_date), MAX(i.modified_at)
                 FROM source_items i JOIN sources s ON s.id = i.source_id JOIN projects p ON p.id = s.project_id
                 WHERE s.workspace_id = ?1 AND p.deleted_at IS NULL AND i.state <> 'removed'
                 AND i.document_id IN (SELECT value FROM json_each(?2))
                 GROUP BY i.document_id ORDER BY i.document_id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![workspace, to_json(&documents)], |r| {
                Ok(DocumentSource {
                    document_id: r.get(0)?,
                    trust: match r.get(1)? {
                        true => Trust::Others,
                        false => Trust::Mine,
                    },
                    source_date: r.get(2)?,
                    modified_at: r.get(3)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn update_source(
        &self,
        workspace: &str,
        id: &str,
        change: &SourceChange,
    ) -> Result<Source> {
        let conn = self.write();
        need_source(&conn, workspace, id)?;
        conn.execute(
            "UPDATE sources SET include = COALESCE(?3, include), exclude = COALESCE(?4, exclude),
             watch = COALESCE(?5, watch), trust = COALESCE(?6, trust), updated_at = ?7
             WHERE workspace_id = ?1 AND id = ?2",
            params![
                workspace,
                id,
                change.include.as_ref().map(to_json),
                change.exclude.as_ref().map(to_json),
                change.watch,
                change.trust.map(Trust::as_str),
                now_ms()
            ],
        )
        .map_err(db)?;
        need_source(&conn, workspace, id)
    }

    pub fn sources_of(&self, workspace: &str, collection: &str) -> Result<Vec<Source>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{SOURCE_SQL} AND s.collection_id = ?2 ORDER BY s.created_at, s.id"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map([workspace, collection], source_row)
                .map_err(db)?,
        )
    }

    pub fn sources_to_continue(&self, workspace: &str) -> Result<Vec<Source>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{SOURCE_SQL} AND (EXISTS (SELECT 1 FROM sync_runs r WHERE r.source_id = s.id AND r.ended_at IS NULL)
                 OR NOT EXISTS (SELECT 1 FROM sync_runs r WHERE r.source_id = s.id))
                 AND (SELECT COUNT(*) FROM (SELECT added + changed + failed AS found FROM sync_runs r
                 WHERE r.source_id = s.id AND r.started_at > COALESCE(s.last_sync_at, 0)
                 ORDER BY r.started_at DESC, r.id DESC LIMIT ?2) WHERE found = 0) < ?2
                 ORDER BY s.created_at, s.id"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(params![workspace, FRUITLESS_RUNS], source_row)
                .map_err(db)?,
        )
    }

    pub fn delete_source(&self, workspace: &str, id: &str) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let collection = need_source(&tx, workspace, id)?.collection_id;
        let documents = documents_of(&tx, id)?;
        let uris = {
            let mut stmt = tx
                .prepare(
                    "SELECT DISTINCT uri FROM source_items
                     WHERE source_id = ?1 AND uri IS NOT NULL AND state <> 'removed'",
                )
                .map_err(db)?;
            collect(stmt.query_map([id], |r| r.get(0)).map_err(db)?)?
        };
        set_removal(&tx, id, &Removal { collection, uris })?;
        tx.execute("DELETE FROM app_settings WHERE key = ?1", [drive_key(id)])
            .map_err(db)?;
        tx.execute(
            "DELETE FROM sources WHERE id = ?1 AND workspace_id = ?2",
            [id, workspace],
        )
        .map_err(db)?;
        remove_unheld(&tx, &documents)?;
        tx.commit().map_err(db)
    }

    pub fn unfinished_removals(&self) -> Result<Vec<String>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT substr(key, length(?1) + 1) FROM app_settings
                 WHERE substr(key, 1, length(?1)) = ?1 ORDER BY key",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([removal_key("")], |r| r.get(0))
                .map_err(db)?,
        )
    }

    pub fn remove_late_documents(&self, source: &str) -> Result<Option<String>> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let note: Option<String> = tx
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                [removal_key(source)],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?;
        let Some(note) = note else {
            return Ok(None);
        };
        let mut removal: Removal =
            serde_json::from_str(&note).map_err(|e| Error::Storage(e.to_string()))?;
        let documents: Vec<String> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id FROM documents WHERE collection_id = ?1
                     AND uri IN (SELECT value FROM json_each(?2)) AND removed_at IS NULL",
                )
                .map_err(db)?;
            collect(
                stmt.query_map(params![removal.collection, to_json(&removal.uris)], |r| {
                    r.get(0)
                })
                .map_err(db)?,
            )?
        };
        remove_unheld(&tx, &documents)?;
        removal.uris.clear();
        set_removal(&tx, source, &removal)?;
        tx.commit().map_err(db)?;
        Ok(Some(removal.collection))
    }

    pub fn close_removal(&self, source: &str) -> Result<()> {
        self.write()
            .execute(
                "DELETE FROM app_settings WHERE key = ?1",
                [removal_key(source)],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn source_document(&self, collection: &str, uri: &str) -> Result<Option<String>> {
        self.read()
            .query_row(
                "SELECT id FROM documents WHERE collection_id = ?1 AND uri = ?2",
                [collection, uri],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)
    }

    pub fn source_prefix(&self, workspace: &str, source: &str) -> Result<Option<String>> {
        let conn = self.read();
        need_source(&conn, workspace, source)?;
        conn.query_row(
            "SELECT substr(d.uri, 1, length(d.uri) - length(i.path)) FROM source_items i
             JOIN documents d ON d.id = i.document_id
             WHERE i.source_id = ?1 AND substr(d.uri, -length(i.path)) = i.path LIMIT 1",
            [source],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)
    }

    pub fn item_counts(&self, workspace: &str, source: &str) -> Result<ItemCounts> {
        let conn = self.read();
        need_source(&conn, workspace, source)?;
        conn.query_row(
            "SELECT COUNT(*) FILTER (WHERE state = 'ok'), COUNT(*) FILTER (WHERE state = 'partial'),
             COUNT(*) FILTER (WHERE state = 'skipped'), COUNT(*) FILTER (WHERE state = 'failed')
             FROM source_items WHERE source_id = ?1",
            [source],
            |r| {
                Ok(ItemCounts {
                    ok: r.get(0)?,
                    partial: r.get(1)?,
                    skipped: r.get(2)?,
                    failed: r.get(3)?,
                })
            },
        )
        .map_err(db)
    }

    pub fn items_in(
        &self,
        workspace: &str,
        source: &str,
        state: ItemState,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<SourceItem>> {
        let conn = self.read();
        need_source(&conn, workspace, source)?;
        let mut stmt = conn
            .prepare(&format!(
                "{ITEM_SQL} AND state = ?2 ORDER BY path LIMIT ?3 OFFSET ?4"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(
                params![source, state.as_str(), limit as i64, offset as i64],
                item_row,
            )
            .map_err(db)?,
        )
    }

    pub fn source_items(&self, workspace: &str, source: &str) -> Result<Vec<SourceItem>> {
        let conn = self.read();
        need_source(&conn, workspace, source)?;
        items(&conn, source)
    }

    pub fn sync_runs(&self, workspace: &str, source: &str, limit: usize) -> Result<Vec<SyncRun>> {
        let conn = self.read();
        need_source(&conn, workspace, source)?;
        let mut stmt = conn
            .prepare(
                "SELECT id, source_id, started_at, ended_at, added, changed, removed, failed FROM sync_runs
                 WHERE source_id = ?1 ORDER BY started_at DESC, id DESC LIMIT ?2",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![source, limit as i64], run_row)
                .map_err(db)?,
        )
    }

    pub fn start_sync(&self, workspace: &str, source: &str) -> Result<String> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need_write_access(&tx, &need_source(&tx, workspace, source)?)?;
        let (id, now) = (new_id(), now_ms());
        tx.execute(
            "UPDATE sync_runs SET ended_at = ?2 WHERE source_id = ?1 AND ended_at IS NULL",
            params![source, now],
        )
        .map_err(db)?;
        tx.execute(
            "INSERT INTO sync_runs (id, source_id, started_at) VALUES (?1, ?2, ?3)",
            params![id, source, now],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(id)
    }

    pub fn apply_listing(
        &self,
        workspace: &str,
        run: &str,
        listing: &SourceListing,
    ) -> Result<SourceChanges> {
        self.apply_files(workspace, run, listing, false)
    }

    pub fn apply_emptied(&self, workspace: &str, run: &str) -> Result<SourceChanges> {
        self.apply_files(workspace, run, &SourceListing::default(), true)
    }

    fn apply_files(
        &self,
        workspace: &str,
        run: &str,
        listing: &SourceListing,
        emptied: bool,
    ) -> Result<SourceChanges> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let open = need_open_run(&tx, workspace, run)?;
        let source = &open.source;
        let known: BTreeMap<String, SourceItem> = items(&tx, source)?
            .into_iter()
            .filter(|i| i.state != ItemState::Removed)
            .map(|i| (i.path.clone(), i))
            .collect();
        let seen: BTreeMap<&str, &SeenFile> =
            listing.files.iter().map(|f| (f.path.as_str(), f)).collect();
        let (unknown, mut missing): (BTreeMap<&str, &SourceItem>, BTreeMap<&str, &SourceItem>) =
            known
                .iter()
                .map(|(path, item)| (path.as_str(), item))
                .filter(|(path, _)| !seen.contains_key(path))
                .partition(|(path, _)| listing.unreadable_folders.iter().any(|f| inside(path, f)));
        if listing.files.is_empty() && !missing.is_empty() && !emptied {
            return Err(Error::Invalid(
                "the source had files and the listing has none; the folder may not be mounted"
                    .into(),
            ));
        }
        let removed = paths_of_removed_documents(&tx, source)?;
        let mut by_hash: HashMap<&str, Vec<&SourceItem>> = HashMap::new();
        for item in missing.values() {
            if let Some(hash) = &item.content_hash {
                by_hash.entry(hash).or_default().push(item);
            }
        }
        let mut changes = SourceChanges::default();
        for (path, file) in &seen {
            let mut item = known.get(*path);
            if item.is_none()
                && let Some(hash) = &file.content_hash
                && let Some([old]) = by_hash.get(hash.as_str()).map(Vec::as_slice)
                && missing.contains_key(old.path.as_str())
                && move_document(&tx, &open, old, file)?
            {
                move_item(&tx, source, &old.path, file)?;
                missing.remove(old.path.as_str());
                changes.renamed.push((old.path.clone(), file.path.clone()));
                item = Some(old);
            }
            if item.is_some_and(|i| is_current(i, file) && !removed.contains(&i.path)) {
                tx.execute(
                    "UPDATE source_items SET uri = ?3, size = ?4, modified_at = ?5 WHERE source_id = ?1 AND path = ?2",
                    params![source, path, file.uri, file.size, file.modified_at],
                )
                .map_err(db)?;
            } else {
                expect_file(&tx, &open, file)?;
                changes.to_read.push((*path).to_owned());
            }
        }
        for path in unknown.keys() {
            tx.execute(
                "UPDATE source_items SET state = 'failed', reason = ?3 WHERE source_id = ?1 AND path = ?2",
                params![source, path, UNREADABLE_FOLDER],
            )
            .map_err(db)?;
        }
        let now = now_ms();
        for (path, item) in &missing {
            tx.execute(
                "UPDATE source_items SET state = 'removed', reason = NULL WHERE source_id = ?1 AND path = ?2",
                [source.as_str(), path],
            )
            .map_err(db)?;
            if let Some(document) = &item.document_id
                && !held_elsewhere(&tx, document, source, path)?
            {
                remove_document(&tx, document, now)?;
            }
            changes.removed.push((*path).to_owned());
        }
        tx.execute(
            "UPDATE sync_runs SET changed = changed + ?2, removed = removed + ?3, failed = failed + ?4 WHERE id = ?1",
            params![
                run,
                changes.renamed.len() as i64,
                changes.removed.len() as i64,
                unknown.len() as i64
            ],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(changes)
    }

    pub fn record_item(&self, workspace: &str, run: &str, item: &SourceItem) -> Result<()> {
        if matches!(item.state, ItemState::Removed | ItemState::Waiting) {
            return Err(Error::Invalid(
                "only a listing says that an item is removed or waiting".into(),
            ));
        }
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let open = need_open_run(&tx, workspace, run)?;
        if let Some(document) = &item.document_id {
            tx.query_row(
                "SELECT 1 FROM documents WHERE id = ?1 AND collection_id = ?2",
                [document, &open.collection],
                |_| Ok(()),
            )
            .optional()
            .map_err(db)?
            .ok_or_else(|| Error::NotFound(format!("document '{document}'")))?;
        }
        let before: Option<(Option<String>, Option<String>, bool)> = tx
            .query_row(
                "SELECT document_id, content_hash, state IN ('removed', 'waiting') FROM source_items
                 WHERE source_id = ?1 AND path = ?2",
                [&open.source, &item.path],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(db)?;
        let read = matches!(item.state, ItemState::Ok | ItemState::Partial);
        let document = item
            .document_id
            .as_ref()
            .or(before.as_ref().and_then(|(document, ..)| document.as_ref()));
        if let Some(document) = document
            && read
            && is_removed(&tx, document)?
        {
            return Err(Error::Invalid(format!(
                "document '{document}' was removed since it was read"
            )));
        }
        let (added, changed) = match &before {
            Some((Some(_), hash, false)) => (false, read && *hash != item.content_hash),
            _ => (read, false),
        };
        tx.execute(
            "INSERT INTO source_items (source_id, path, document_id, size, modified_at, content_hash, source_date, state, reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(source_id, path) DO UPDATE SET document_id = COALESCE(excluded.document_id, document_id),
             size = excluded.size, modified_at = excluded.modified_at,
             content_hash = COALESCE(excluded.content_hash, content_hash),
             source_date = COALESCE(excluded.source_date, source_date), state = excluded.state, reason = excluded.reason",
            params![
                open.source,
                item.path,
                item.document_id,
                item.size,
                item.modified_at,
                item.content_hash,
                item.source_date,
                item.state.as_str(),
                item.reason
            ],
        )
        .map_err(db)?;
        tx.execute(
            "UPDATE sync_runs SET added = added + ?2, changed = changed + ?3, failed = failed + ?4 WHERE id = ?1",
            params![run, added, changed, item.state == ItemState::Failed],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn finish_sync(&self, workspace: &str, run: &str) -> Result<()> {
        self.close_run(workspace, run, SourceStatus::Ready, true)
    }

    pub fn finish_file(&self, workspace: &str, run: &str) -> Result<()> {
        self.close_run(workspace, run, SourceStatus::Ready, false)
    }

    pub fn source_not_reachable(&self, workspace: &str, run: &str) -> Result<()> {
        self.close_run(workspace, run, SourceStatus::NotReachable, false)
    }

    pub fn drive_of_source(&self, source: &str) -> Result<Option<u64>> {
        let drive = self.setting(&drive_key(source))?;
        Ok(drive.and_then(|drive| drive.parse().ok()))
    }

    pub fn set_drive_of_source(&self, source: &str, drive: u64) -> Result<()> {
        self.set_setting(&drive_key(source), &drive.to_string())?;
        self.write()
            .execute(
                "DELETE FROM app_settings WHERE key LIKE ?1 || '%'
                 AND substr(key, length(?1) + 1) NOT IN (SELECT id FROM sources)",
                [drive_key("")],
            )
            .map_err(db)?;
        Ok(())
    }

    fn close_run(
        &self,
        workspace: &str,
        run: &str,
        status: SourceStatus,
        synced: bool,
    ) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let open = need_open_run(&tx, workspace, run)?;
        let now = now_ms();
        tx.execute(
            "UPDATE sync_runs SET ended_at = ?2 WHERE id = ?1",
            params![run, now],
        )
        .map_err(db)?;
        tx.execute(
            "UPDATE sources SET status = ?2, last_sync_at = CASE WHEN ?3 THEN ?4 ELSE last_sync_at END,
             updated_at = ?4 WHERE id = ?1 AND workspace_id = ?5",
            params![open.source, status.as_str(), synced, now, workspace],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn removed_chunks(&self, index_id: &str) -> Result<Vec<(String, Vec<u64>)>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT c.document_id, c.pk FROM documents d JOIN chunk_revisions c ON c.document_id = d.id
                 WHERE d.removed_at IS NOT NULL AND c.index_id = ?1 ORDER BY c.document_id, c.pk DESC",
            )
            .map_err(db)?;
        let rows: Vec<(String, i64)> = collect(
            stmt.query_map([index_id], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(db)?,
        )?;
        let mut found: Vec<(String, Vec<u64>)> = Vec::new();
        for (document, pk) in rows {
            match found.last_mut() {
                Some((last, pks)) if *last == document => pks.push(pk as u64),
                _ => found.push((document, vec![pk as u64])),
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::{assert_rows_kept, dump, older_database};
    use crate::{DEFAULT_PROJECT, LOCAL_WORKSPACE, NewProject, ProjectAccess};
    use lumen_core::types::{ChunkDraft, Collection, DocKind, LlmPolicy, SourceDoc};

    const HERE: &str = LOCAL_WORKSPACE;

    struct Folder {
        _dir: tempfile::TempDir,
        store: Store,
        collection: Collection,
        index: String,
        source: Source,
    }

    fn new_source(collection: &str) -> NewSource {
        NewSource {
            project_id: DEFAULT_PROJECT.into(),
            collection_id: collection.into(),
            location: " /home/me/notes ".into(),
            ..NewSource::default()
        }
    }

    fn doc(uri: &str, text: &str) -> SourceDoc {
        SourceDoc {
            uri: uri.into(),
            title: last_part(uri).into(),
            kind: DocKind::Text,
            language: None,
            text: text.into(),
        }
    }

    fn seen(path: &str, text: &str) -> SeenFile {
        SeenFile {
            path: path.into(),
            uri: format!("notes/{path}"),
            size: Some(text.len() as i64),
            modified_at: Some(1),
            content_hash: Some(text.into()),
        }
    }

    fn listing(files: &[(&str, &str)]) -> SourceListing {
        SourceListing {
            files: files.iter().map(|(p, t)| seen(p, t)).collect(),
            ..SourceListing::default()
        }
    }

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|(a, b)| ((*a).into(), (*b).into()))
            .collect()
    }

    fn folder() -> Folder {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let collection = store
            .create_collection("docs", LlmPolicy::LocalOnly)
            .unwrap();
        let (index, _) = store
            .find_or_create_index(
                &collection.id,
                "fixed",
                "hash-384",
                "flat",
                384,
                &serde_json::json!({}),
            )
            .unwrap();
        let source = store
            .create_source(HERE, &new_source(&collection.id), "owner")
            .unwrap();
        Folder {
            _dir: dir,
            store,
            collection,
            index: index.id,
            source,
        }
    }

    impl Folder {
        fn read(&self, run: &str, file: &SeenFile) -> String {
            let text = file.content_hash.as_deref().unwrap();
            let (document, _) = self
                .store
                .upsert_document(&self.collection.id, &doc(&file.uri, text))
                .unwrap();
            let draft = ChunkDraft {
                start: 0,
                end: text.len(),
                heading_path: vec![],
                text: text.into(),
            };
            self.store
                .replace_chunks(&self.index, &document.id, &[draft])
                .unwrap();
            let item = SourceItem {
                path: file.path.clone(),
                document_id: Some(document.id.clone()),
                content_hash: file.content_hash.clone(),
                ..SourceItem::default()
            };
            self.store.record_item(HERE, run, &item).unwrap();
            document.id
        }

        fn sync_listing(&self, listing: &SourceListing) -> SourceChanges {
            let run = self.store.start_sync(HERE, &self.source.id).unwrap();
            let changes = if listing.files.is_empty() {
                self.store.apply_emptied(HERE, &run).unwrap()
            } else {
                self.store.apply_listing(HERE, &run, listing).unwrap()
            };
            for file in listing
                .files
                .iter()
                .filter(|f| changes.to_read.contains(&f.path))
            {
                self.read(&run, file);
            }
            self.store.finish_sync(HERE, &run).unwrap();
            changes
        }

        fn sync(&self, files: &[(&str, &str)]) -> SourceChanges {
            self.sync_listing(&listing(files))
        }

        fn import(&self, file: &SeenFile) -> String {
            let text = file.content_hash.as_deref().unwrap();
            let doc = doc(&file.uri, text);
            let added = self.store.upsert_document(&self.collection.id, &doc);
            added.unwrap().0.id
        }

        fn cut_off(&self, files: &[(&str, &str)]) {
            let run = self.store.start_sync(HERE, &self.source.id).unwrap();
            let files = listing(files);
            let changes = self.store.apply_listing(HERE, &run, &files).unwrap();
            for file in &files.files {
                if changes.to_read.contains(&file.path) {
                    self.import(file);
                }
            }
        }

        fn project(&self) -> String {
            let new = NewProject {
                name: "p".into(),
                ..NewProject::default()
            };
            let id = self.store.create_project(HERE, &new, "owner").unwrap().id;
            self.link(&id, ProjectAccess::Write);
            id
        }

        fn link(&self, project: &str, access: ProjectAccess) {
            self.store
                .link_collection(HERE, project, &self.collection.id, access)
                .unwrap();
        }

        fn source_of(&self, project: &str) -> Source {
            let new = NewSource {
                project_id: project.into(),
                ..new_source(&self.collection.id)
            };
            self.store.create_source(HERE, &new, "owner").unwrap()
        }

        fn documents(&self) -> Vec<(String, String)> {
            self.store
                .documents(&self.collection.id)
                .unwrap()
                .into_iter()
                .map(|d| (d.uri, d.id))
                .collect()
        }

        fn uris(&self) -> Vec<String> {
            self.documents().into_iter().map(|(uri, _)| uri).collect()
        }

        fn id_of(&self, uri: &str) -> String {
            let found = self.documents().into_iter().find(|(u, _)| u == uri);
            found.unwrap().1
        }

        fn chunk_texts(&self) -> Vec<String> {
            let pks = self.store.index_chunks(&self.index).unwrap();
            let mut texts: Vec<_> = self
                .store
                .chunks_by_pks(&pks)
                .unwrap()
                .into_values()
                .map(|c| c.text)
                .collect();
            texts.sort();
            texts
        }

        fn states(&self) -> Vec<(String, ItemState)> {
            self.store
                .source_items(HERE, &self.source.id)
                .unwrap()
                .into_iter()
                .map(|i| (i.path, i.state))
                .collect()
        }

        fn counts(&self) -> (u32, u32, u32, u32) {
            let run = &self.store.sync_runs(HERE, &self.source.id, 1).unwrap()[0];
            (run.added, run.changed, run.removed, run.failed)
        }

        fn status(&self) -> SourceStatus {
            let found = self.store.source(HERE, &self.source.id).unwrap();
            found.unwrap().status
        }
    }

    fn refused<T: std::fmt::Debug>(result: Result<T>) {
        assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
    }

    fn not_found<T: std::fmt::Debug>(result: Result<T>) {
        assert!(matches!(result, Err(Error::NotFound(_))), "{result:?}");
    }

    #[test]
    fn a_source_is_saved_changed_and_listed() {
        let f = folder();
        assert_eq!(f.source.location, "/home/me/notes");
        assert_eq!(f.source.status, SourceStatus::Waiting);
        assert_eq!(f.source.trust, Trust::Others);
        assert!(!f.source.watch);
        let change = SourceChange {
            include: Some(vec!["*.md".into()]),
            watch: Some(true),
            trust: Some(Trust::Mine),
            ..SourceChange::default()
        };
        let changed = f.store.update_source(HERE, &f.source.id, &change).unwrap();
        assert_eq!(changed.include, ["*.md"]);
        assert!(changed.exclude.is_empty());
        assert!(changed.watch);
        assert_eq!(changed.trust, Trust::Mine);
        assert_eq!(f.store.sources(HERE, DEFAULT_PROJECT).unwrap(), [changed]);
    }

    #[test]
    fn a_location_is_needed_and_carries_no_password() {
        let f = folder();
        for (kind, location) in [
            (SourceKind::Folder, "  "),
            (SourceKind::Git, "https://me:marked@example.com/a.git"),
            (SourceKind::Git, "https://marked@example.com/a.git"),
            (SourceKind::Git, "ssh://git:marked@example.com/a.git"),
            (SourceKind::Web, "https://me:marked@example.com/a"),
        ] {
            let new = NewSource {
                kind,
                location: location.into(),
                ..new_source(&f.collection.id)
            };
            let error = f.store.create_source(HERE, &new, "owner").unwrap_err();
            assert!(matches!(error, Error::Invalid(_)), "{location}: {error}");
            assert!(!error.to_string().contains("marked"), "{error}");
        }
        for (kind, location) in [
            (SourceKind::Git, "git@example.com:a/b.git"),
            (SourceKind::Git, "ssh://git@example.com/a.git"),
            (SourceKind::Web, "https://example.com/a?page=2"),
        ] {
            let new = NewSource {
                kind,
                location: location.into(),
                ..new_source(&f.collection.id)
            };
            f.store.create_source(HERE, &new, "owner").unwrap();
        }
    }

    #[test]
    fn a_deleted_file_leaves_every_search_table_and_keeps_its_revisions() {
        let f = folder();
        f.sync(&[("a.md", "old"), ("b.md", "bee")]);
        f.sync(&[("a.md", "new"), ("b.md", "bee")]);
        assert_eq!(f.counts(), (0, 1, 0, 0));
        let gone = f.id_of("notes/a.md");
        let indexed = f.store.index_chunks(&f.index).unwrap();

        let changes = f.sync(&[("b.md", "bee")]);
        assert_eq!(changes.removed, ["a.md"]);
        assert!(changes.to_read.is_empty());
        assert_eq!(f.counts(), (0, 0, 1, 0));
        assert_eq!(f.uris(), ["notes/b.md"]);
        assert_eq!(f.chunk_texts(), ["bee"]);
        let store = &f.store;
        let id = &f.collection.id;
        assert!(store.documents_containing(id, "new").unwrap().is_empty());
        assert_eq!(store.collection(id).unwrap().unwrap().document_count, 1);
        assert_eq!(store.document_revisions(&gone).unwrap().len(), 2);
        assert_eq!(
            store.document_text_at(&gone, 2).unwrap().as_deref(),
            Some("new")
        );
        let removed = store.removed_chunks(&f.index).unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].0, gone);
        assert!(indexed.contains(&removed[0].1[0]));
        assert_eq!(
            f.states(),
            [
                ("a.md".into(), ItemState::Removed),
                ("b.md".into(), ItemState::Ok)
            ]
        );
    }

    #[test]
    fn symbols_notes_and_dates_of_a_deleted_file_are_not_used() {
        use lumen_core::types::{Symbol, SymbolKind};
        let f = folder();
        let text = "---\nvalid_until: 2020-01-01\n---\nfn go() {}";
        f.sync(&[("changelog.md", text)]);
        let id = f.id_of("notes/changelog.md");
        let symbol = Symbol {
            name: "go".into(),
            kind: SymbolKind::Item,
            start: 0,
            head_end: 5,
            end: 9,
        };
        f.store.put_symbols(&id, 1, &[symbol]).unwrap();
        let used = || {
            let c = &f.collection.id;
            (
                f.store.symbol_bodies(c, "go", None, 8).unwrap().len(),
                f.store.release_notes(c).unwrap().len(),
                f.store.dated(c, None).unwrap().len(),
            )
        };
        assert_eq!(used(), (1, 1, 1));
        f.sync(&[]);
        assert_eq!(used(), (0, 0, 0));
    }

    #[test]
    fn a_question_about_the_past_still_finds_a_file_deleted_later() {
        let f = folder();
        f.sync(&[("a.md", "old rule")]);
        f.sync(&[]);
        f.store
            .write()
            .execute_batch(
                "UPDATE document_revisions SET created_at = 1000; UPDATE documents SET removed_at = 2000",
            )
            .unwrap();
        let at = |time| f.store.replay(&f.index, &f.collection.id, time).unwrap();
        assert!(at(500).chunks.is_empty());
        let past = at(1500);
        assert_eq!(past.chunks.len(), 1);
        assert!(past.hidden.contains(&past.chunks[0].0));
        assert!(at(2500).chunks.is_empty());
    }

    #[test]
    fn an_unreachable_folder_deletes_nothing() {
        let f = folder();
        f.sync(&[("a.md", "one"), ("b.md", "two")]);
        f.store
            .write()
            .execute("UPDATE sources SET last_sync_at = 5", [])
            .unwrap();
        let synced = f.store.source(HERE, &f.source.id).unwrap().unwrap();
        assert_eq!(synced.status, SourceStatus::Ready);
        let (documents, states) = (f.documents(), f.states());
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        f.store.source_not_reachable(HERE, &run).unwrap();
        assert_eq!(f.status(), SourceStatus::NotReachable);
        assert_eq!(f.documents(), documents);
        assert_eq!(f.states(), states);
        assert_eq!(f.chunk_texts(), ["one", "two"]);
        assert_eq!(f.counts(), (0, 0, 0, 0));
        let source = f.store.source(HERE, &f.source.id).unwrap().unwrap();
        assert_eq!(source.last_sync_at, Some(5));
        let back = f.sync(&[("a.md", "one"), ("b.md", "two")]);
        assert_eq!(back, SourceChanges::default());
        assert_eq!(f.status(), SourceStatus::Ready);
    }

    #[test]
    fn files_in_a_folder_that_cannot_be_read_are_kept() {
        let f = folder();
        f.sync(&[("a.md", "one"), ("in/b.md", "two"), ("inside.md", "three")]);
        let changes = f.sync_listing(&SourceListing {
            unreadable_folders: vec!["in/".into()],
            ..listing(&[("a.md", "one")])
        });
        assert_eq!(changes.removed, ["inside.md"]);
        assert_eq!(f.counts(), (0, 0, 1, 1));
        assert_eq!(f.uris(), ["notes/a.md", "notes/in/b.md"]);
        let kept = f.id_of("notes/in/b.md");
        assert_eq!(
            f.states(),
            [
                ("a.md".into(), ItemState::Ok),
                ("in/b.md".into(), ItemState::Failed),
                ("inside.md".into(), ItemState::Removed)
            ]
        );
        let changes = f.sync(&[("a.md", "one"), ("in/b.md", "two")]);
        assert_eq!(changes.to_read, ["in/b.md"]);
        assert_eq!(f.id_of("notes/in/b.md"), kept);
    }

    #[test]
    fn a_renamed_file_keeps_its_document_and_its_chunks() {
        let f = folder();
        f.sync(&[("a.md", "one"), ("b.md", "two")]);
        let id = f.id_of("notes/a.md");
        let chunks = f.store.index_chunks(&f.index).unwrap();
        let changes = f.sync(&[("b.md", "two"), ("new/c.md", "one")]);
        assert_eq!(changes.renamed, pairs(&[("a.md", "new/c.md")]));
        assert!(changes.to_read.is_empty() && changes.removed.is_empty());
        assert_eq!(f.counts(), (0, 1, 0, 0));
        assert_eq!(f.id_of("notes/new/c.md"), id);
        assert_eq!(f.store.document(&id).unwrap().unwrap().title, "c.md");
        assert_eq!(f.store.index_chunks(&f.index).unwrap(), chunks);
        assert_eq!(
            f.states(),
            [
                ("b.md".into(), ItemState::Ok),
                ("new/c.md".into(), ItemState::Ok)
            ]
        );
        assert_eq!(
            f.sync(&[("b.md", "two"), ("new/c.md", "one")]),
            SourceChanges::default()
        );
    }

    #[test]
    fn a_copy_or_an_unclear_rename_is_a_new_document() {
        let f = folder();
        f.sync(&[("a.md", "one")]);
        let id = f.id_of("notes/a.md");
        let copied = f.sync(&[("a.md", "one"), ("b.md", "one")]);
        assert_eq!(copied.to_read, ["b.md"]);
        assert_eq!(f.id_of("notes/a.md"), id);
        let unclear = f.sync(&[("c.md", "one")]);
        assert!(unclear.renamed.is_empty());
        assert_eq!(unclear.to_read, ["c.md"]);
        assert_eq!(unclear.removed, ["a.md", "b.md"]);
        assert_eq!(f.uris(), ["notes/c.md"]);
        let split = f.sync(&[("d.md", "one"), ("e.md", "one")]);
        assert_eq!(split.renamed, pairs(&[("c.md", "d.md")]));
        assert_eq!(split.to_read, ["e.md"]);
        assert!(split.removed.is_empty());
        assert_eq!(f.uris(), ["notes/d.md", "notes/e.md"]);
    }

    #[test]
    fn a_file_moved_to_the_name_of_a_deleted_one_takes_its_place() {
        let f = folder();
        f.sync(&[("a.md", "one"), ("b.md", "two")]);
        let first = f.id_of("notes/a.md");
        f.sync(&[("b.md", "two")]);
        let changes = f.sync(&[("a.md", "two")]);
        assert_eq!(changes.to_read, ["a.md"]);
        assert_eq!(changes.removed, ["b.md"]);
        assert_eq!(f.documents(), pairs(&[("notes/a.md", &first)]));
        assert_eq!(f.chunk_texts(), ["two"]);
        assert_eq!(f.store.document_revisions(&first).unwrap().len(), 2);
    }

    #[test]
    fn a_file_that_comes_back_is_the_same_document_and_its_old_chunks_are_named() {
        let f = folder();
        f.sync(&[("a.md", "one")]);
        let id = f.id_of("notes/a.md");
        let old = f.store.index_chunks(&f.index).unwrap();
        for text in ["one", "two"] {
            f.sync(&[]);
            assert!(f.documents().is_empty());
            let run = f.store.start_sync(HERE, &f.source.id).unwrap();
            let back = listing(&[("a.md", text)]);
            let changes = f.store.apply_listing(HERE, &run, &back).unwrap();
            assert_eq!(changes.to_read, ["a.md"]);
            let before = f.store.removed_chunks(&f.index).unwrap()[0].1[0];
            f.store
                .upsert_document(&f.collection.id, &doc("notes/a.md", text))
                .unwrap();
            let (stale, _) = f.store.replace_chunks(&f.index, &id, &[]).unwrap();
            assert!(stale.contains(&before), "{text}");
            f.read(&run, &back.files[0]);
            assert_eq!(f.id_of("notes/a.md"), id);
            assert_eq!(f.chunk_texts(), [text]);
            assert!(f.store.removed_chunks(&f.index).unwrap().is_empty());
        }
        assert!(!f.store.index_chunks(&f.index).unwrap().contains(&old[0]));
    }

    #[test]
    fn an_import_that_is_still_running_cannot_bring_chunks_of_a_deleted_file_back() {
        let f = folder();
        f.sync(&[("a.md", "one")]);
        let id = f.id_of("notes/a.md");
        f.sync(&[]);
        let draft = ChunkDraft {
            start: 0,
            end: 3,
            heading_path: vec![],
            text: "one".into(),
        };
        let (_, added) = f.store.replace_chunks(&f.index, &id, &[draft]).unwrap();
        assert!(added.is_empty());
        assert!(f.chunk_texts().is_empty());
        assert_eq!(f.store.removed_chunks(&f.index).unwrap().len(), 1);
    }

    #[test]
    fn a_document_stays_while_another_source_still_has_it() {
        let f = folder();
        f.sync(&[("a.md", "one")]);
        let other = f
            .store
            .create_source(HERE, &new_source(&f.collection.id), "owner")
            .unwrap();
        let second = Folder { source: other, ..f };
        second.sync(&[("a.md", "one")]);
        let renamed = second.sync(&[("b.md", "one")]);
        assert!(renamed.renamed.is_empty());
        assert_eq!(second.uris(), ["notes/a.md", "notes/b.md"]);
    }

    #[test]
    fn deleting_a_source_removes_only_the_documents_it_alone_holds() {
        let f = folder();
        f.sync(&[("a.md", "one"), ("b.md", "two"), ("gone.md", "three")]);
        f.sync(&[("a.md", "one"), ("b.md", "two")]);
        let (first, shared) = (f.id_of("notes/a.md"), f.id_of("notes/b.md"));
        let deleted = f.source.id.clone();
        let other = f
            .store
            .create_source(HERE, &new_source(&f.collection.id), "owner")
            .unwrap();
        let f = Folder { source: other, ..f };
        f.sync(&[("b.md", "two")]);
        let back = f
            .store
            .upsert_document(&f.collection.id, &doc("notes/gone.md", "three"))
            .unwrap()
            .0
            .id;

        f.store.delete_source(HERE, &deleted).unwrap();
        assert!(f.store.source(HERE, &deleted).unwrap().is_none());
        assert_eq!(f.uris(), ["notes/b.md", "notes/gone.md"]);
        assert_eq!(
            (f.id_of("notes/b.md"), f.id_of("notes/gone.md")),
            (shared, back)
        );
        assert_eq!(f.chunk_texts(), ["two"]);
        assert_eq!(
            f.store.document_text_at(&first, 1).unwrap().as_deref(),
            Some("one")
        );
        let removed = f.store.removed_chunks(&f.index).unwrap();
        assert!(removed.iter().any(|(document, _)| *document == first));
        assert_eq!(f.states(), [("b.md".into(), ItemState::Ok)]);
        not_found(f.store.delete_source(HERE, &deleted));
    }

    #[test]
    fn documents_read_after_their_source_was_deleted_are_removed_and_uploads_stay() {
        let f = folder();
        f.sync(&[("a.md", "one")]);
        let upload = |uri: &str| {
            let added = f.store.upsert_document(&f.collection.id, &doc(uri, uri));
            added.unwrap();
        };
        upload("letter.md");
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        let files = listing(&[("a.md", "one"), ("late.md", "late"), ("b.md", "two")]);
        f.store.apply_listing(HERE, &run, &files).unwrap();
        f.store.set_drive_of_source(&f.source.id, 7).unwrap();
        let place = new_source(&f.collection.id);
        let other = f.store.create_source(HERE, &place, "owner").unwrap();
        f.store.delete_source(HERE, &f.source.id).unwrap();
        assert_eq!(f.store.drive_of_source(&f.source.id).unwrap(), None);
        assert_eq!(f.uris(), ["letter.md"]);
        for uri in ["notes/a.md", "notes/b.md", "notes/late.md"] {
            upload(uri);
        }
        let run = f.store.start_sync(HERE, &other.id).unwrap();
        let held = listing(&[("b.md", "two")]);
        f.store.apply_listing(HERE, &run, &held).unwrap();

        let id = &f.source.id;
        assert_eq!(f.store.unfinished_removals().unwrap(), [id.as_str()]);
        let collection = f.store.remove_late_documents(id).unwrap();
        assert_eq!(collection.as_ref(), Some(&f.collection.id));
        assert_eq!(f.uris(), ["letter.md", "notes/b.md"]);
        assert_eq!(f.store.unfinished_removals().unwrap(), [id.as_str()]);

        upload("notes/late.md");
        f.store.remove_late_documents(id).unwrap();
        assert_eq!(f.uris(), ["letter.md", "notes/b.md", "notes/late.md"]);
        f.store.close_removal(id).unwrap();
        assert!(f.store.unfinished_removals().unwrap().is_empty());
        assert_eq!(f.store.remove_late_documents(id).unwrap(), None);
    }

    #[test]
    fn items_are_counted_and_paged_by_state() {
        let f = folder();
        f.sync(&[("a.md", "one")]);
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        for (path, state) in [
            ("x.md", ItemState::Failed),
            ("y.md", ItemState::Failed),
            ("z.png", ItemState::Skipped),
            ("p.pdf", ItemState::Partial),
        ] {
            let item = SourceItem {
                path: path.into(),
                state,
                ..SourceItem::default()
            };
            f.store.record_item(HERE, &run, &item).unwrap();
        }
        let id = &f.source.id;
        let counts = ItemCounts {
            ok: 1,
            partial: 1,
            skipped: 1,
            failed: 2,
        };
        assert_eq!(f.store.item_counts(HERE, id).unwrap(), counts);
        let page = |offset| {
            let items = f.store.items_in(HERE, id, ItemState::Failed, offset, 1);
            let paths = items.unwrap().into_iter().map(|i| i.path);
            paths.collect::<Vec<_>>()
        };
        assert_eq!(page(0), ["x.md"]);
        assert_eq!(page(1), ["y.md"]);
        assert_eq!(
            f.store.source_prefix(HERE, id).unwrap().as_deref(),
            Some("notes/")
        );
    }

    #[test]
    fn the_drive_of_a_source_is_remembered_until_the_source_is_gone() {
        let f = folder();
        let place = new_source(&f.collection.id);
        let other = f.store.create_source(HERE, &place, "owner").unwrap().id;
        let id = &f.source.id;
        assert_eq!(f.store.drive_of_source(id).unwrap(), None);
        f.store.set_drive_of_source(id, 7).unwrap();
        f.store.set_drive_of_source(&other, u64::MAX).unwrap();
        assert_eq!(f.store.drive_of_source(id).unwrap(), Some(7));
        f.store
            .write()
            .execute("DELETE FROM sources WHERE id = ?1", [id])
            .unwrap();
        f.store.set_drive_of_source(&other, 9).unwrap();
        assert_eq!(f.store.drive_of_source(id).unwrap(), None);
        assert_eq!(f.store.drive_of_source(&other).unwrap(), Some(9));
    }

    #[test]
    fn a_failed_file_keeps_its_document_and_is_tried_again() {
        let f = folder();
        f.sync(&[("a.md", "one")]);
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        let failed = SourceItem {
            path: "a.md".into(),
            state: ItemState::Failed,
            reason: Some("locked".into()),
            ..SourceItem::default()
        };
        f.store.record_item(HERE, &run, &failed).unwrap();
        let skipped = SourceItem {
            path: "b.bin".into(),
            state: ItemState::Skipped,
            content_hash: Some("bytes".into()),
            ..SourceItem::default()
        };
        f.store.record_item(HERE, &run, &skipped).unwrap();
        f.store.finish_sync(HERE, &run).unwrap();
        assert_eq!(f.counts(), (0, 0, 0, 1));
        assert_eq!(f.uris(), ["notes/a.md"]);
        let changes = f.sync(&[("a.md", "one"), ("b.bin", "bytes")]);
        assert_eq!(changes.to_read, ["a.md", "b.bin"]);
        assert_eq!(f.counts(), (0, 0, 0, 0));
        let refused = SourceItem {
            state: ItemState::Removed,
            ..failed
        };
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        assert!(matches!(
            f.store.record_item(HERE, &run, &refused),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn a_source_is_continued_until_it_is_finished_or_gets_nowhere() {
        let f = folder();
        let waiting = || {
            let sources = f.store.sources_to_continue(HERE).unwrap();
            sources.into_iter().map(|s| s.id).collect::<Vec<_>>()
        };
        let start = || f.store.start_sync(HERE, &f.source.id).unwrap();
        let id = [f.source.id.clone()];
        assert_eq!(waiting(), id);
        assert!(f.store.sources_to_continue("other").unwrap().is_empty());
        for _ in 0..3 {
            f.sync(&[("a.md", "one")]);
        }
        assert!(waiting().is_empty());
        std::thread::sleep(std::time::Duration::from_millis(2));
        start();
        start();
        assert_eq!(waiting(), id);
        let run = start();
        assert!(waiting().is_empty());
        let files = listing(&[("a.md", "two")]);
        f.store.apply_listing(HERE, &run, &files).unwrap();
        f.read(&run, &files.files[0]);
        assert_eq!(waiting(), id);
        f.store.source_not_reachable(HERE, &run).unwrap();
        assert!(waiting().is_empty());
    }

    #[test]
    fn reading_one_file_is_no_check_of_the_folder() {
        let f = folder();
        f.sync(&[("a.md", "one")]);
        let checked = || {
            let source = f.store.source(HERE, &f.source.id).unwrap().unwrap();
            (source.status, source.last_sync_at)
        };
        let before = checked();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        f.store.finish_file(HERE, &run).unwrap();
        assert_eq!(checked(), before);
        assert!(f.store.sources_to_continue(HERE).unwrap().is_empty());
    }

    #[test]
    fn an_import_cut_off_in_the_middle_is_read_again() {
        let f = folder();
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        let files = listing(&[("a.md", "one"), ("b.md", "two")]);
        let changes = f.store.apply_listing(HERE, &run, &files).unwrap();
        assert_eq!(changes.to_read, ["a.md", "b.md"]);
        f.read(&run, &files.files[0]);
        let next = f.store.start_sync(HERE, &f.source.id).unwrap();
        for refused in [
            f.store.apply_listing(HERE, &run, &listing(&[])).err(),
            f.store.finish_sync(HERE, &run).err(),
            f.store.source_not_reachable(HERE, &run).err(),
        ] {
            assert!(matches!(refused, Some(Error::Invalid(_))), "{refused:?}");
        }
        let changes = f.store.apply_listing(HERE, &next, &files).unwrap();
        assert_eq!(changes.to_read, ["b.md"]);
        assert_eq!(f.uris(), ["notes/a.md"]);
    }

    #[test]
    fn a_file_deleted_after_a_cut_off_import_leaves_search() {
        let f = folder();
        f.cut_off(&[("a.md", "one"), ("b.md", "two")]);
        assert_eq!(f.uris(), ["notes/a.md", "notes/b.md"]);
        let waiting = |path: &str| (path.into(), ItemState::Waiting);
        assert_eq!(f.states(), [waiting("a.md"), waiting("b.md")]);
        let changes = f.sync(&[("b.md", "two")]);
        assert_eq!(changes.removed, ["a.md"]);
        assert_eq!(changes.to_read, ["b.md"]);
        assert_eq!(f.counts(), (1, 0, 1, 0));
        assert_eq!(f.uris(), ["notes/b.md"]);
    }

    #[test]
    fn a_file_that_came_back_and_was_cut_off_leaves_search_when_it_is_deleted_again() {
        let f = folder();
        f.sync(&[("a.md", "one"), ("b.md", "two")]);
        f.sync(&[("b.md", "two")]);
        f.cut_off(&[("a.md", "one"), ("b.md", "two")]);
        assert_eq!(f.uris(), ["notes/a.md", "notes/b.md"]);
        assert_eq!(f.sync(&[("b.md", "two")]).removed, ["a.md"]);
        assert_eq!(f.uris(), ["notes/b.md"]);
    }

    #[test]
    fn a_file_that_came_back_and_was_cut_off_is_read_again() {
        let f = folder();
        f.sync(&[("a.md", "one"), ("b.md", "two")]);
        f.sync(&[("b.md", "two")]);
        f.cut_off(&[("a.md", "one"), ("b.md", "two")]);
        let again = f.sync(&[("a.md", "one"), ("b.md", "two")]);
        assert_eq!(again.to_read, ["a.md"]);
        let done = f.sync(&[("a.md", "one"), ("b.md", "two")]);
        assert_eq!(done, SourceChanges::default());
    }

    #[test]
    fn a_failed_read_after_a_cut_off_import_still_knows_its_document() {
        let f = folder();
        f.cut_off(&[("a.md", "one"), ("b.md", "two")]);
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        let files = listing(&[("a.md", "one"), ("b.md", "two")]);
        f.store.apply_listing(HERE, &run, &files).unwrap();
        let failed = SourceItem {
            path: "a.md".into(),
            state: ItemState::Failed,
            ..SourceItem::default()
        };
        f.store.record_item(HERE, &run, &failed).unwrap();
        f.sync(&[("b.md", "two")]);
        assert_eq!(f.uris(), ["notes/b.md"]);
    }

    #[test]
    fn a_document_renamed_to_the_name_of_a_waiting_file_belongs_to_both() {
        let f = folder();
        f.sync(&[("a.md", "one")]);
        let id = f.id_of("notes/a.md");
        let other = f.source_of(DEFAULT_PROJECT);
        let run = f.store.start_sync(HERE, &other.id).unwrap();
        let waiting = listing(&[("b.md", "one")]);
        f.store.apply_listing(HERE, &run, &waiting).unwrap();
        assert_eq!(f.sync(&[("b.md", "one")]).renamed.len(), 1);
        let items = f.store.source_items(HERE, &other.id).unwrap();
        assert_eq!(items[0].document_id, Some(id));
    }

    #[test]
    fn a_renamed_file_is_known_by_its_new_name() {
        let f = folder();
        f.sync(&[("a.md", "one"), ("b.md", "two")]);
        f.sync(&[("b.md", "two"), ("c.md", "one")]);
        let id = f.id_of("notes/c.md");
        f.store
            .write()
            .execute("DELETE FROM documents WHERE id = ?1", [&id])
            .unwrap();
        f.import(&seen("c.md", "one"));
        assert_eq!(f.sync(&[("b.md", "two")]).removed, ["c.md"]);
        assert_eq!(f.uris(), ["notes/b.md"]);
    }

    #[test]
    fn an_empty_listing_deletes_nothing_unless_the_caller_means_it() {
        let f = folder();
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        let nothing = f.store.apply_listing(HERE, &run, &listing(&[])).unwrap();
        assert_eq!(nothing, SourceChanges::default());
        f.sync(&[("a.md", "one"), ("b.md", "two")]);
        let states = f.states();
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        refused(f.store.apply_listing(HERE, &run, &listing(&[])));
        assert_eq!(f.uris(), ["notes/a.md", "notes/b.md"]);
        assert_eq!(f.states(), states);
        let changes = f.store.apply_emptied(HERE, &run).unwrap();
        assert_eq!(changes.removed, ["a.md", "b.md"]);
        assert!(f.uris().is_empty());
    }

    #[test]
    fn a_top_folder_that_cannot_be_read_deletes_nothing() {
        for folder_name in ["", "/", ".", "./"] {
            let f = folder();
            f.sync(&[("a.md", "one"), ("in/b.md", "two")]);
            let run = f.store.start_sync(HERE, &f.source.id).unwrap();
            let unreadable = SourceListing {
                unreadable_folders: vec![folder_name.into()],
                ..SourceListing::default()
            };
            let changes = f.store.apply_listing(HERE, &run, &unreadable).unwrap();
            assert_eq!(changes, SourceChanges::default(), "{folder_name:?}");
            assert_eq!(f.uris(), ["notes/a.md", "notes/in/b.md"]);
        }
        let path = "in/b.md";
        for name in ["in", "in/", "./in", "./in/", ".//in"] {
            assert!(inside(path, name), "{name:?}");
        }
        for name in ["i", "in/b", "in/b.md", "other", "in/b.md/c"] {
            assert!(!inside(path, name), "{name:?}");
        }
    }

    #[test]
    fn a_project_that_lost_write_access_changes_nothing() {
        let f = folder();
        let project = f.project();
        let source = f.source_of(&project);
        let f = Folder { source, ..f };
        f.sync(&[("a.md", "one")]);
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        f.link(&project, ProjectAccess::Read);
        not_found(f.store.start_sync(HERE, &f.source.id));
        not_found(f.store.apply_emptied(HERE, &run));
        not_found(f.store.record_item(HERE, &run, &SourceItem::default()));
        assert_eq!(f.uris(), ["notes/a.md"]);
        f.link(&project, ProjectAccess::Write);
        f.store.apply_emptied(HERE, &run).unwrap();
        assert!(f.uris().is_empty());
    }

    #[test]
    fn a_run_opened_before_its_project_was_deleted_changes_nothing() {
        let f = folder();
        let project = f.project();
        let source = f.source_of(&project);
        let f = Folder { source, ..f };
        f.sync(&[("a.md", "one")]);
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        f.store.delete_project(HERE, &project).unwrap();
        not_found(f.store.apply_emptied(HERE, &run));
        not_found(
            f.store
                .apply_listing(HERE, &run, &listing(&[("b.md", "two")])),
        );
        not_found(f.store.record_item(HERE, &run, &SourceItem::default()));
        not_found(f.store.finish_sync(HERE, &run));
        assert_eq!(f.uris(), ["notes/a.md"]);
    }

    #[test]
    fn a_source_that_can_no_longer_sync_holds_no_document() {
        for deleted in [true, false] {
            let f = folder();
            let first = f.source.clone();
            let project = f.project();
            let source = f.source_of(&project);
            let f = Folder { source, ..f };
            f.sync(&[("a.md", "one")]);
            let f = Folder { source: first, ..f };
            f.sync(&[("a.md", "one")]);
            if deleted {
                f.store.delete_project(HERE, &project).unwrap();
            } else {
                f.link(&project, ProjectAccess::Read);
            }
            f.sync(&[]);
            assert!(f.uris().is_empty(), "deleted: {deleted}");
        }
    }

    #[test]
    fn a_source_that_can_sync_again_reads_what_was_removed_meanwhile() {
        let f = folder();
        let first = f.source.clone();
        let project = f.project();
        let second = f.source_of(&project);
        let f = Folder {
            source: second.clone(),
            ..f
        };
        f.sync(&[("a.md", "one")]);
        let f = Folder { source: first, ..f };
        f.sync(&[("a.md", "one")]);
        f.link(&project, ProjectAccess::Read);
        f.sync(&[]);
        f.link(&project, ProjectAccess::Write);
        let f = Folder {
            source: second,
            ..f
        };
        assert_eq!(f.sync(&[("a.md", "one")]).to_read, ["a.md"]);
        assert_eq!(f.uris(), ["notes/a.md"]);
    }

    #[test]
    fn a_file_another_source_is_reading_stays() {
        let f = folder();
        f.sync(&[("a.md", "one")]);
        let first = f.source.clone();
        let source = f.source_of(DEFAULT_PROJECT);
        let f = Folder { source, ..f };
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        let files = listing(&[("a.md", "one")]);
        f.store.apply_listing(HERE, &run, &files).unwrap();
        f.import(&files.files[0]);
        let f = Folder { source: first, ..f };
        f.sync(&[]);
        assert_eq!(f.uris(), ["notes/a.md"]);
        f.read(&run, &files.files[0]);
        assert_eq!(f.chunk_texts(), ["one"]);
    }

    #[test]
    fn a_document_removed_after_it_was_read_is_not_recorded() {
        let f = folder();
        let file = seen("a.md", "one");
        let id = f.import(&file);
        f.store
            .write()
            .execute("UPDATE documents SET removed_at = 5", [])
            .unwrap();
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        let read = SourceItem {
            path: "a.md".into(),
            document_id: Some(id),
            ..SourceItem::default()
        };
        refused(f.store.record_item(HERE, &run, &read));
        let files = listing(&[("a.md", "one")]);
        f.store.apply_listing(HERE, &run, &files).unwrap();
        let unnamed = SourceItem {
            document_id: None,
            ..read
        };
        refused(f.store.record_item(HERE, &run, &unnamed));
        for state in [ItemState::Removed, ItemState::Waiting] {
            let item = SourceItem {
                state,
                ..unnamed.clone()
            };
            refused(f.store.record_item(HERE, &run, &item));
        }
        assert_eq!(f.sync(&[("a.md", "one")]).to_read, ["a.md"]);
        assert_eq!(f.uris(), ["notes/a.md"]);
    }

    #[test]
    fn another_workspace_sees_and_changes_nothing() {
        let f = folder();
        let s = &f.store;
        f.sync(&[("a.md", "one")]);
        s.write()
            .execute_batch(
                "INSERT INTO workspaces (id, name, created_by, created_at, updated_at)
                 VALUES ('far', 'Far', 'owner', 1, 1);
                 INSERT INTO collections (id, name, created_at, workspace_id) VALUES ('theirs', 'theirs', 1, 'far');",
            )
            .unwrap();
        let id = &f.source.id;
        let run = s.start_sync(HERE, id).unwrap();
        not_found(s.create_source("far", &new_source(&f.collection.id), "owner"));
        not_found(s.create_source(HERE, &new_source("theirs"), "owner"));
        not_found(s.update_source("far", id, &SourceChange::default()));
        not_found(s.source_items("far", id));
        not_found(s.sync_runs("far", id, 9));
        not_found(s.item_counts("far", id));
        not_found(s.items_in("far", id, ItemState::Ok, 0, 9));
        not_found(s.source_prefix("far", id));
        not_found(s.delete_source("far", id));
        not_found(s.start_sync("far", id));
        not_found(s.apply_listing("far", &run, &listing(&[])));
        not_found(s.apply_emptied("far", &run));
        not_found(s.record_item("far", &run, &SourceItem::default()));
        not_found(s.finish_sync("far", &run));
        not_found(s.source_not_reachable("far", &run));
        assert!(s.source("far", id).unwrap().is_none());
        assert!(s.sources("far", DEFAULT_PROJECT).unwrap().is_empty());
        assert!(s.sources_of("far", &f.collection.id).unwrap().is_empty());
        assert_eq!(s.sources_of(HERE, &f.collection.id).unwrap().len(), 1);
        assert_eq!(f.uris(), ["notes/a.md"]);
        s.finish_sync(HERE, &run).unwrap();
    }

    #[test]
    fn a_source_needs_a_project_that_can_write_and_documents_of_its_collection() {
        let f = folder();
        let s = &f.store;
        let project = NewProject {
            name: "p".into(),
            ..NewProject::default()
        };
        let project = s.create_project(HERE, &project, "owner").unwrap().id;
        let new = NewSource {
            project_id: project.clone(),
            ..new_source(&f.collection.id)
        };
        not_found(s.create_source(HERE, &new, "owner"));
        s.link_collection(HERE, &project, &f.collection.id, ProjectAccess::Read)
            .unwrap();
        not_found(s.create_source(HERE, &new, "owner"));
        s.link_collection(HERE, &project, &f.collection.id, ProjectAccess::Write)
            .unwrap();
        let made = s.create_source(HERE, &new, "owner").unwrap();
        s.delete_project(HERE, &project).unwrap();
        assert!(s.source(HERE, &made.id).unwrap().is_none());
        not_found(s.start_sync(HERE, &made.id));

        let other = s.create_collection("other", LlmPolicy::LocalOnly).unwrap();
        let (foreign, _) = s.upsert_document(&other.id, &doc("x.md", "x")).unwrap();
        let run = s.start_sync(HERE, &f.source.id).unwrap();
        let item = SourceItem {
            path: "x.md".into(),
            document_id: Some(foreign.id),
            ..SourceItem::default()
        };
        not_found(s.record_item(HERE, &run, &item));
    }

    #[test]
    fn a_document_says_whose_it_is_and_which_dates_are_known() {
        let f = folder();
        let run = f.store.start_sync(HERE, &f.source.id).unwrap();
        let file = seen("a.md", "one");
        f.store
            .apply_listing(HERE, &run, &listing(&[("a.md", "one")]))
            .unwrap();
        let document = f.import(&file);
        let item = SourceItem {
            path: file.path.clone(),
            document_id: Some(document.clone()),
            content_hash: file.content_hash.clone(),
            modified_at: Some(5),
            source_date: Some(3),
            ..SourceItem::default()
        };
        f.store.record_item(HERE, &run, &item).unwrap();
        f.store.finish_sync(HERE, &run).unwrap();
        let ids = [document.clone(), "unknown".to_string()];
        let known = |trust| DocumentSource {
            document_id: document.clone(),
            trust,
            source_date: Some(3),
            modified_at: Some(5),
        };
        let found = || f.store.document_sources(HERE, &ids).unwrap();
        assert_eq!(found(), [known(Trust::Others)]);
        let change = SourceChange {
            trust: Some(Trust::Mine),
            ..SourceChange::default()
        };
        f.store.update_source(HERE, &f.source.id, &change).unwrap();
        assert_eq!(found(), [known(Trust::Mine)]);
        assert_eq!(f.store.document_sources("far", &ids).unwrap(), []);
        f.sync(&[]);
        assert_eq!(found(), []);
    }

    #[test]
    fn an_upgrade_to_sources_keeps_every_row() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 25);
        Connection::open(&path)
            .unwrap()
            .execute_batch("INSERT INTO project_collections VALUES ('default', 'c1', 'write')")
            .unwrap();
        let before = dump(&path);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.documents("c1").unwrap().len(), 1);
        let source = s.create_source(HERE, &new_source("c1"), "owner").unwrap();
        assert_eq!(source.status, SourceStatus::Waiting);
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
