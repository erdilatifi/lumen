use lumen_core::remap::{Follower, Remap};
use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::conversation::stored_names;
use crate::evidence::{add_span, current_span, drop_unused_spans};
use crate::meta::{Store, collect, db, to_json};
use crate::new_id;
use crate::workspace::{need_open_project, need_workspace};

pub const MAX_STATEMENT_CHARS: usize = 2_000;
pub const SUGGESTED: u8 = 1;
pub const CONFIRMED: u8 = 2;
pub const VERIFIED: u8 = 3;
const LUMEN: &str = "lumen";
const FACT_SQL: &str =
    "SELECT f.id, f.workspace_id, f.project_id, f.kind, f.statement, f.level, f.origin,
    CASE WHEN f.status = 'active' AND f.expires_at <= ?2 THEN 'expired' ELSE f.status END,
    f.replaced_by, f.valid_from, f.expires_at, f.confirmed_at, f.verified_at, f.created_by, f.created_at, f.updated_at,
    f.origin <> 'user' OR COALESCE(p.llm_policy, 'remote_allowed') <> 'remote_allowed' OR EXISTS (
        SELECT 1 FROM fact_sources l JOIN spans s ON s.id = l.span_id JOIN documents d ON d.id = s.document_id
        JOIN collections k ON k.id = d.collection_id WHERE l.fact_id = f.id AND k.llm_policy <> 'remote_allowed')
    FROM facts f LEFT JOIN projects p ON p.id = f.project_id WHERE f.workspace_id = ?1 AND p.deleted_at IS NULL";

stored_names!(FactKind {
    Fact = "fact",
    Preference = "preference",
    Decision = "decision",
    Instruction = "instruction",
    WayOfWorking = "way_of_working"
});
stored_names!(FactOrigin {
    User = "user",
    Conversation = "conversation",
    Document = "document",
    Tool = "tool",
    Import = "import"
});
stored_names!(FactStatus {
    Active = "active",
    Replaced = "replaced",
    Revoked = "revoked",
    Expired = "expired"
});
stored_names!(FactReason {
    Created = "created",
    Confirmed = "confirmed",
    Verified = "verified",
    Corrected = "corrected",
    Replaced = "replaced",
    Revoked = "revoked",
    PlaceChanged = "place_changed",
    PlaceVanished = "place_vanished",
    DocumentRemoved = "document_removed"
});

impl FactOrigin {
    pub fn highest_level(self) -> u8 {
        match self {
            Self::User => CONFIRMED,
            Self::Conversation | Self::Document | Self::Tool | Self::Import => SUGGESTED,
        }
    }
}

pub struct CheckedStatement {
    pub statement: String,
    pub text_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Fact {
    pub id: String,
    pub workspace_id: String,
    pub project_id: Option<String>,
    pub kind: FactKind,
    pub statement: String,
    pub level: u8,
    pub origin: FactOrigin,
    pub status: FactStatus,
    pub replaced_by: Option<String>,
    pub valid_from: Option<i64>,
    pub expires_at: Option<i64>,
    pub confirmed_at: Option<i64>,
    pub verified_at: Option<i64>,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub local_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FactPlace {
    pub document_id: String,
    pub revision: u32,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FactSource {
    Message(String),
    Place(FactPlace),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct FactLink {
    pub source: FactSource,
    pub supports: bool,
}

#[derive(Debug, Clone, Default)]
pub struct NewFact {
    pub project_id: Option<String>,
    pub kind: FactKind,
    pub statement: String,
    pub origin: FactOrigin,
    pub level: Option<u8>,
    pub source: Option<FactSource>,
    pub readable_collections: Vec<String>,
    pub valid_from: Option<i64>,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct FactChange {
    pub project_id: Option<Option<String>>,
    pub kind: Option<FactKind>,
    pub statement: Option<String>,
    pub valid_from: Option<Option<i64>>,
    pub expires_at: Option<Option<i64>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactScope {
    Everywhere,
    Project(String),
}

#[derive(Debug, Clone, Default)]
pub struct FactFilter {
    pub scope: Option<FactScope>,
    pub kind: Option<FactKind>,
    pub level: Option<u8>,
    pub origin: Option<FactOrigin>,
    pub status: Option<FactStatus>,
    pub search: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct FactEvent {
    pub id: i64,
    pub fact_id: String,
    pub old_level: Option<u8>,
    pub new_level: u8,
    pub reason: FactReason,
    pub created_by: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ForgottenFacts {
    pub ids: Vec<String>,
    pub log_cleaned: bool,
    pub answers: usize,
}

struct Draft {
    project_id: Option<String>,
    kind: FactKind,
    statement: String,
    origin: FactOrigin,
    level: u8,
    source: Option<FactSource>,
    readable_collections: Vec<String>,
    valid_from: Option<i64>,
    expires_at: Option<i64>,
}

impl FactFilter {
    fn keeps(&self, fact: &Fact) -> bool {
        let words = self.search.as_deref().map(comparable).unwrap_or_default();
        self.scope.as_ref().is_none_or(|scope| match scope {
            FactScope::Everywhere => fact.project_id.is_none(),
            FactScope::Project(id) => fact.project_id.as_ref() == Some(id),
        }) && self.kind.is_none_or(|kind| kind == fact.kind)
            && self.level.is_none_or(|level| level == fact.level)
            && self.origin.is_none_or(|origin| origin == fact.origin)
            && self.status.is_none_or(|status| status == fact.status)
            && comparable(&fact.statement).contains(&words)
    }
}

fn fact_row(r: &Row) -> rusqlite::Result<Fact> {
    Ok(Fact {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        project_id: r.get(2)?,
        kind: FactKind::parse(&r.get::<_, String>(3)?)?,
        statement: r.get(4)?,
        level: r.get(5)?,
        origin: FactOrigin::parse(&r.get::<_, String>(6)?)?,
        status: FactStatus::parse(&r.get::<_, String>(7)?)?,
        replaced_by: r.get(8)?,
        valid_from: r.get(9)?,
        expires_at: r.get(10)?,
        confirmed_at: r.get(11)?,
        verified_at: r.get(12)?,
        created_by: r.get(13)?,
        created_at: r.get(14)?,
        updated_at: r.get(15)?,
        local_only: r.get(16)?,
    })
}

fn event_row(r: &Row) -> rusqlite::Result<FactEvent> {
    Ok(FactEvent {
        id: r.get(0)?,
        fact_id: r.get(1)?,
        old_level: r.get(2)?,
        new_level: r.get(3)?,
        reason: FactReason::parse(&r.get::<_, String>(4)?)?,
        created_by: r.get(5)?,
        created_at: r.get(6)?,
    })
}

fn comparable(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn checked_statement(statement: &str) -> Result<String> {
    let statement = statement.trim();
    if statement.is_empty() || statement.chars().count() > MAX_STATEMENT_CHARS {
        return Err(Error::Invalid(format!(
            "a statement must have 1 to {MAX_STATEMENT_CHARS} characters"
        )));
    }
    Ok(statement.into())
}

fn check_dates(valid_from: Option<i64>, expires_at: Option<i64>) -> Result<()> {
    if let (Some(from), Some(until)) = (valid_from, expires_at)
        && from >= until
    {
        return Err(Error::Invalid("a fact must start before it expires".into()));
    }
    Ok(())
}

fn draft(new: &NewFact) -> Result<Draft> {
    let highest = new.origin.highest_level();
    let level = new.level.unwrap_or(highest);
    if level > highest {
        return Err(Error::Invalid(format!(
            "a fact with the origin '{}' starts at level {highest} or lower",
            new.origin.as_str()
        )));
    }
    check_dates(new.valid_from, new.expires_at)?;
    Ok(Draft {
        project_id: new.project_id.clone(),
        kind: new.kind,
        statement: checked_statement(&new.statement)?,
        origin: new.origin,
        level,
        source: new.source.clone(),
        readable_collections: new.readable_collections.clone(),
        valid_from: new.valid_from,
        expires_at: new.expires_at,
    })
}

fn all_facts(conn: &Connection, workspace: &str) -> Result<Vec<Fact>> {
    let mut stmt = conn
        .prepare(&format!("{FACT_SQL} ORDER BY f.updated_at DESC, f.id DESC"))
        .map_err(db)?;
    collect(
        stmt.query_map(params![workspace, now_ms()], fact_row)
            .map_err(db)?,
    )
}

fn find_fact(conn: &Connection, workspace: &str, id: &str) -> Result<Option<Fact>> {
    conn.query_row(
        &format!("{FACT_SQL} AND f.id = ?3"),
        params![workspace, now_ms(), id],
        fact_row,
    )
    .optional()
    .map_err(db)
}

fn need_fact(conn: &Connection, workspace: &str, id: &str) -> Result<Fact> {
    find_fact(conn, workspace, id)?.ok_or_else(|| Error::NotFound(format!("fact '{id}'")))
}

fn need_active(conn: &Connection, workspace: &str, id: &str) -> Result<Fact> {
    let fact = need_fact(conn, workspace, id)?;
    if fact.status != FactStatus::Active {
        return Err(not_active(&fact));
    }
    Ok(fact)
}

fn need_verifiable(conn: &Connection, workspace: &str, id: &str) -> Result<Fact> {
    let fact = need_active(conn, workspace, id)?;
    if fact.level < CONFIRMED {
        return Err(Error::Invalid(format!(
            "fact '{id}' must be confirmed before a source can support it"
        )));
    }
    Ok(fact)
}

fn need_active_or_expired(conn: &Connection, workspace: &str, id: &str) -> Result<Fact> {
    let fact = need_fact(conn, workspace, id)?;
    if !matches!(fact.status, FactStatus::Active | FactStatus::Expired) {
        return Err(not_active(&fact));
    }
    Ok(fact)
}

fn not_active(fact: &Fact) -> Error {
    Error::Conflict(format!("fact '{}' is {}", fact.id, fact.status.as_str()))
}

fn check_scope(conn: &Connection, workspace: &str, project: Option<&str>) -> Result<()> {
    match project {
        Some(project) => need_open_project(conn, workspace, project).map(|_| ()),
        None => need_workspace(conn, workspace).map(|_| ()),
    }
}

fn same_statement(
    conn: &Connection,
    workspace: &str,
    owner: &str,
    project: Option<&str>,
    statement: &str,
) -> Result<Option<Fact>> {
    let statement = comparable(statement);
    Ok(all_facts(conn, workspace)?.into_iter().find(|fact| {
        fact.status == FactStatus::Active
            && fact.created_by == owner
            && fact.project_id.as_deref() == project
            && comparable(&fact.statement) == statement
    }))
}

fn already_there(fact: &Fact) -> Error {
    Error::Conflict(format!("fact '{}' already says this", fact.id))
}

fn stays_here(fact: &Fact, instead: &str) -> Error {
    Error::Conflict(format!(
        "fact '{}' must not be sent to a remote model; {instead}",
        fact.id
    ))
}

fn add_event(
    conn: &Connection,
    fact: &str,
    (old, new): (Option<u8>, u8),
    reason: FactReason,
    by: &str,
    now: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO fact_events (fact_id, old_level, new_level, reason, created_by, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![fact, old, new, reason.as_str(), by, now],
    )
    .map_err(db)?;
    Ok(())
}

fn link(
    conn: &Connection,
    workspace: &str,
    fact: &str,
    source: &FactSource,
    readable: &[String],
) -> Result<()> {
    match source {
        FactSource::Message(id) => {
            let linked = conn
                .execute(
                    "INSERT INTO fact_sources (fact_id, message_id) SELECT ?1, m.id FROM messages m
                     JOIN conversations c ON c.id = m.conversation_id JOIN projects p ON p.id = c.project_id
                     WHERE m.workspace_id = ?2 AND m.id = ?3 AND c.deleted_at IS NULL AND p.deleted_at IS NULL",
                    [fact, workspace, id],
                )
                .map_err(db)?;
            if linked == 0 {
                return Err(Error::NotFound(format!("message '{id}'")));
            }
        }
        FactSource::Place(place) => {
            let span = span_of(conn, workspace, place, readable)?;
            conn.execute(
                "INSERT INTO fact_sources (fact_id, span_id) VALUES (?1, ?2)",
                [fact, &span],
            )
            .map_err(db)?;
        }
    }
    Ok(())
}

fn span_of(
    conn: &Connection,
    workspace: &str,
    place: &FactPlace,
    readable: &[String],
) -> Result<String> {
    let collection: Option<String> = conn
        .query_row(
            "SELECT collection_id FROM documents WHERE id = ?1",
            [&place.document_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?;
    if !collection.is_some_and(|id| readable.contains(&id)) {
        return Err(Error::NotFound(format!("document '{}'", place.document_id)));
    }
    current_span(
        conn,
        workspace,
        &place.document_id,
        place.revision,
        (place.start, place.end),
    )
}

fn insert(
    conn: &Connection,
    workspace: &str,
    new: &Draft,
    (owner, by): (&str, &str),
    now: i64,
) -> Result<String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO facts (id, workspace_id, project_id, kind, statement, level, origin, valid_from, expires_at,
         confirmed_at, created_by, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
        params![
            id,
            workspace,
            new.project_id,
            new.kind.as_str(),
            new.statement,
            new.level,
            new.origin.as_str(),
            new.valid_from,
            new.expires_at,
            (new.level >= CONFIRMED).then_some(now),
            owner,
            now
        ],
    )
    .map_err(db)?;
    if let Some(source) = &new.source {
        link(conn, workspace, &id, source, &new.readable_collections)?;
    }
    add_event(conn, &id, (None, new.level), FactReason::Created, by, now)?;
    Ok(id)
}

fn stop_support(conn: &Connection, fact: &str) -> Result<()> {
    conn.execute(
        "UPDATE fact_sources SET supports = 0 WHERE fact_id = ?1 AND supports = 1",
        [fact],
    )
    .map_err(db)?;
    Ok(())
}

pub(crate) fn follow_revision(
    conn: &Connection,
    document: &str,
    revision: u32,
    text: &str,
    now: i64,
) -> Result<()> {
    let links: Vec<(String, String, String, i64, i64)> = {
        let mut stmt = conn
            .prepare(
                "SELECT l.fact_id, s.id, s.workspace_id, s.start, s.\"end\" FROM fact_sources l
                 JOIN spans s ON s.id = l.span_id WHERE s.document_id = ?1 AND l.supports = 1
                 AND s.workspace_id = (SELECT k.workspace_id FROM documents d
                     JOIN collections k ON k.id = d.collection_id WHERE d.id = ?1) ORDER BY l.fact_id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([document], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .map_err(db)?,
        )?
    };
    if links.is_empty() {
        return Ok(());
    }
    let old: String = conn
        .query_row(
            "SELECT text FROM document_revisions WHERE document_id = ?1 AND revision = ?2",
            params![document, revision - 1],
            |r| r.get(0),
        )
        .map_err(db)?;
    let places = Follower::new(&old, text);
    for (fact, span, workspace, start, end) in links {
        let reason = match places.follow(start as usize, end as usize) {
            Remap::Exact { start, end } | Remap::Moved { start, end } => {
                let anchor = places.anchor(start, end);
                let moved = add_span(conn, &workspace, document, revision, (start, end), &anchor)?;
                conn.execute(
                    "UPDATE fact_sources SET span_id = ?3 WHERE fact_id = ?1 AND span_id = ?2",
                    [&fact, &span, &moved],
                )
                .map_err(db)?;
                continue;
            }
            Remap::Changed { .. } => FactReason::PlaceChanged,
            Remap::Stale => FactReason::PlaceVanished,
        };
        conn.execute(
            "UPDATE facts SET level = ?2, verified_at = NULL, updated_at = ?3 WHERE id = ?1 AND workspace_id = ?4",
            params![fact, CONFIRMED, now, workspace],
        )
        .map_err(db)?;
        stop_support(conn, &fact)?;
        let levels = (Some(VERIFIED), CONFIRMED);
        add_event(conn, &fact, levels, reason, LUMEN, now)?;
    }
    Ok(())
}

fn with_all_it_replaced(conn: &Connection, workspace: &str, id: &str) -> Result<Vec<String>> {
    let mut stmt = conn
        .prepare(
            "WITH RECURSIVE gone(id) AS (SELECT ?1 UNION SELECT f.id FROM facts f JOIN gone g ON f.replaced_by = g.id
                 WHERE f.workspace_id = ?2)
             SELECT id FROM gone",
        )
        .map_err(db)?;
    collect(stmt.query_map([id, workspace], |r| r.get(0)).map_err(db)?)
}

struct ForeignKeysOff<'a>(&'a mut Connection);

impl<'a> ForeignKeysOff<'a> {
    fn on(conn: &'a mut Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA foreign_keys=OFF;").map_err(db)?;
        Ok(Self(conn))
    }
}

impl Drop for ForeignKeysOff<'_> {
    fn drop(&mut self) {
        if let Err(error) = self.0.execute_batch("PRAGMA foreign_keys=ON;") {
            tracing::error!(%error, "foreign keys stay off until the next start");
        }
    }
}

fn answers_using(conn: &Connection, workspace: &str, ids: &[String]) -> Result<usize> {
    conn.query_row(
        "SELECT COUNT(DISTINCT m.id) FROM messages m, json_each(m.parts) part,
            json_each(part.value, '$.facts') used
         WHERE m.workspace_id = ?1 AND json_extract(part.value, '$.type') = 'memory'
            AND used.value IN (SELECT value FROM json_each(?2))",
        params![workspace, to_json(&ids)],
        |r| r.get::<_, i64>(0),
    )
    .map(|found| found.unsigned_abs() as usize)
    .map_err(db)
}

fn erase(conn: &mut Connection, workspace: &str, id: &str) -> Result<Vec<String>> {
    let tx = conn.transaction().map_err(db)?;
    need_fact(&tx, workspace, id)?;
    let ids = with_all_it_replaced(&tx, workspace, id)?;
    let wording = Wording::of(&tx, workspace, &ids)?;
    for id in &ids {
        tx.execute("DELETE FROM fact_sources WHERE fact_id = ?1", [id])
            .map_err(db)?;
        tx.execute("DELETE FROM fact_events WHERE fact_id = ?1", [id])
            .map_err(db)?;
    }
    tx.execute(
        "CREATE TEMP TABLE kept_facts AS SELECT * FROM facts WHERE id NOT IN (SELECT value FROM json_each(?1))",
        [to_json(&ids)],
    )
    .map_err(db)?;
    tx.execute_batch(
        "DELETE FROM facts; INSERT INTO facts SELECT * FROM kept_facts ORDER BY rowid; DROP TABLE kept_facts;",
    )
    .map_err(db)?;
    drop_unused_spans(&tx)?;
    wording.wipe(&tx)?;
    tx.commit().map_err(db)?;
    Ok(ids)
}

impl Store {
    pub fn remember_fact(&self, workspace: &str, new: &NewFact, by: &str) -> Result<(Fact, bool)> {
        let new = draft(new)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let project = new.project_id.as_deref();
        check_scope(&tx, workspace, project)?;
        if let Some(known) = same_statement(&tx, workspace, by, project, &new.statement)? {
            return Ok((known, false));
        }
        let id = insert(&tx, workspace, &new, (by, by), now_ms())?;
        let fact = need_fact(&tx, workspace, &id)?;
        tx.commit().map_err(db)?;
        Ok((fact, true))
    }

    pub fn fact(&self, workspace: &str, id: &str) -> Result<Option<Fact>> {
        find_fact(&self.read(), workspace, id)
    }

    pub fn verifiable_fact(&self, workspace: &str, id: &str) -> Result<Fact> {
        need_verifiable(&self.read(), workspace, id)
    }

    pub fn facts(&self, workspace: &str, filter: &FactFilter) -> Result<Vec<Fact>> {
        let mut found = all_facts(&self.read(), workspace)?;
        found.retain(|fact| filter.keeps(fact));
        Ok(found)
    }

    pub fn confirm_fact(&self, workspace: &str, id: &str, by: &str) -> Result<Fact> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let old = need_active(&tx, workspace, id)?;
        if old.level >= CONFIRMED {
            return Ok(old);
        }
        let now = now_ms();
        tx.execute(
            "UPDATE facts SET level = ?2, confirmed_at = ?3, updated_at = ?3 WHERE id = ?1 AND workspace_id = ?4",
            params![id, CONFIRMED, now, workspace],
        )
        .map_err(db)?;
        let levels = (Some(old.level), CONFIRMED);
        add_event(&tx, id, levels, FactReason::Confirmed, by, now)?;
        let fact = need_fact(&tx, workspace, id)?;
        tx.commit().map_err(db)?;
        Ok(fact)
    }

    pub fn verify_fact(
        &self,
        workspace: &str,
        id: &str,
        place: &FactPlace,
        checked: &CheckedStatement,
        readable_collections: &[String],
        by: &str,
    ) -> Result<Fact> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let old = need_verifiable(&tx, workspace, id)?;
        let span = span_of(&tx, workspace, place, readable_collections)?;
        let text_hash: String = tx
            .query_row(
                "SELECT text_hash FROM spans WHERE id = ?1 AND workspace_id = ?2",
                [span.as_str(), workspace],
                |r| r.get(0),
            )
            .map_err(db)?;
        if old.statement != checked.statement || text_hash != checked.text_hash {
            return Err(Error::Conflict(format!(
                "fact '{id}' or its source changed while it was checked"
            )));
        }
        let now = now_ms();
        stop_support(&tx, id)?;
        tx.execute(
            "INSERT INTO fact_sources (fact_id, span_id, supports) VALUES (?1, ?2, 1)
             ON CONFLICT(fact_id, span_id) DO UPDATE SET supports = 1",
            [id, &span],
        )
        .map_err(db)?;
        tx.execute(
            "UPDATE facts SET level = ?2, verified_at = ?3, updated_at = ?3 WHERE id = ?1 AND workspace_id = ?4",
            params![id, VERIFIED, now, workspace],
        )
        .map_err(db)?;
        let levels = (Some(old.level), VERIFIED);
        add_event(&tx, id, levels, FactReason::Verified, by, now)?;
        let fact = need_fact(&tx, workspace, id)?;
        tx.commit().map_err(db)?;
        Ok(fact)
    }

    pub fn correct_fact(
        &self,
        workspace: &str,
        id: &str,
        change: &FactChange,
        by: &str,
    ) -> Result<Fact> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let old = need_active_or_expired(&tx, workspace, id)?;
        let statement = match &change.statement {
            Some(statement) => checked_statement(statement)?,
            None => old.statement.clone(),
        };
        let project = change.project_id.clone().unwrap_or(old.project_id.clone());
        let valid_from = change.valid_from.unwrap_or(old.valid_from);
        let expires_at = change.expires_at.unwrap_or(old.expires_at);
        check_dates(valid_from, expires_at)?;
        if project != old.project_id {
            check_scope(&tx, workspace, project.as_deref())?;
        }
        if let Some(other) = same_statement(
            &tx,
            workspace,
            &old.created_by,
            project.as_deref(),
            &statement,
        )? && other.id != id
        {
            return Err(already_there(&other));
        }
        let now = now_ms();
        let reworded = statement != old.statement;
        let level = if reworded { CONFIRMED } else { old.level };
        tx.execute(
            "UPDATE facts SET project_id = ?2, kind = ?3, statement = ?4, valid_from = ?5, expires_at = ?6,
             level = ?7, confirmed_at = ?8, verified_at = ?9, updated_at = ?10 WHERE id = ?1 AND workspace_id = ?11",
            params![
                id,
                project,
                change.kind.unwrap_or(old.kind).as_str(),
                statement,
                valid_from,
                expires_at,
                level,
                if reworded { Some(now) } else { old.confirmed_at },
                if reworded { None } else { old.verified_at },
                now,
                workspace
            ],
        )
        .map_err(db)?;
        if reworded {
            stop_support(&tx, id)?;
        }
        let levels = (Some(old.level), level);
        add_event(&tx, id, levels, FactReason::Corrected, by, now)?;
        let fact = need_fact(&tx, workspace, id)?;
        if old.local_only && !fact.local_only {
            return Err(stays_here(
                &old,
                "it cannot move to a place where that is allowed",
            ));
        }
        tx.commit().map_err(db)?;
        Ok(fact)
    }

    pub fn replace_fact(&self, workspace: &str, id: &str, new: &NewFact, by: &str) -> Result<Fact> {
        let new = draft(new)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let old = need_active_or_expired(&tx, workspace, id)?;
        if old.level >= CONFIRMED && new.level < CONFIRMED {
            return Err(Error::Invalid(format!(
                "fact '{id}' is confirmed, only the user can replace it"
            )));
        }
        if old.local_only && comparable(&old.statement) == comparable(&new.statement) {
            return Err(stays_here(
                &old,
                "correct it, or replace it with other words",
            ));
        }
        let project = new.project_id.as_deref();
        check_scope(&tx, workspace, project)?;
        if let Some(known) =
            same_statement(&tx, workspace, &old.created_by, project, &new.statement)?
        {
            return Err(already_there(&known));
        }
        let now = now_ms();
        let next = insert(&tx, workspace, &new, (&old.created_by, by), now)?;
        tx.execute(
            "UPDATE facts SET status = 'replaced', replaced_by = ?2, updated_at = ?3 WHERE id = ?1 AND workspace_id = ?4",
            params![id, next, now, workspace],
        )
        .map_err(db)?;
        let levels = (Some(old.level), old.level);
        add_event(&tx, id, levels, FactReason::Replaced, by, now)?;
        let fact = need_fact(&tx, workspace, &next)?;
        tx.commit().map_err(db)?;
        Ok(fact)
    }

    pub fn revoke_fact(&self, workspace: &str, id: &str, by: &str) -> Result<Fact> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let old = need_active_or_expired(&tx, workspace, id)?;
        let now = now_ms();
        tx.execute(
            "UPDATE facts SET status = 'revoked', updated_at = ?2 WHERE id = ?1 AND workspace_id = ?3",
            params![id, now, workspace],
        )
        .map_err(db)?;
        let levels = (Some(old.level), old.level);
        add_event(&tx, id, levels, FactReason::Revoked, by, now)?;
        let fact = need_fact(&tx, workspace, id)?;
        tx.commit().map_err(db)?;
        Ok(fact)
    }

    pub fn forget_fact(&self, workspace: &str, id: &str) -> Result<ForgottenFacts> {
        let mut conn = self.write();
        let ids = erase(ForeignKeysOff::on(&mut conn)?.0, workspace, id)?;
        let log_cleaned = conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
                r.get::<_, i64>(0)
            })
            .is_ok_and(|busy| busy == 0);
        let answers = answers_using(&conn, workspace, &ids)?;
        Ok(ForgottenFacts {
            ids,
            log_cleaned,
            answers,
        })
    }

    pub fn fact_links(&self, workspace: &str, id: &str) -> Result<Vec<FactLink>> {
        let conn = self.read();
        need_fact(&conn, workspace, id)?;
        let mut stmt = conn
            .prepare(
                "SELECT l.message_id, s.document_id, s.revision, s.start, s.\"end\", l.supports FROM fact_sources l
                 JOIN facts f ON f.id = l.fact_id LEFT JOIN spans s ON s.id = l.span_id
                 WHERE l.fact_id = ?1 AND f.workspace_id = ?2 ORDER BY l.rowid",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([id, workspace], |r| {
                let source = match r.get::<_, Option<String>>(0)? {
                    Some(message) => FactSource::Message(message),
                    None => FactSource::Place(FactPlace {
                        document_id: r.get(1)?,
                        revision: r.get(2)?,
                        start: r.get::<_, i64>(3)? as usize,
                        end: r.get::<_, i64>(4)? as usize,
                    }),
                };
                Ok(FactLink {
                    source,
                    supports: r.get(5)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn fact_events(&self, workspace: &str, id: &str) -> Result<Vec<FactEvent>> {
        let conn = self.read();
        need_fact(&conn, workspace, id)?;
        let mut stmt = conn
            .prepare(
                "SELECT id, fact_id, old_level, new_level, reason, created_by, created_at
                 FROM fact_events WHERE fact_id = ?1 ORDER BY id",
            )
            .map_err(db)?;
        collect(stmt.query_map([id], event_row).map_err(db)?)
    }
}

mod wipe;

use wipe::Wording;

pub use wipe::SHORTEST_WORDING_WIPED_EVERYWHERE;

#[cfg(test)]
mod tests;
