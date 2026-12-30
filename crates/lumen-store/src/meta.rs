use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use lumen_core::temporal::{Dated, Validity, front_matter};
use lumen_core::types::{
    Chunk, ChunkDraft, Collection, DocKind, Document, DocumentRevision, IndexInfo, IndexStatus,
    LlmPolicy, SourceDoc, Symbol, SymbolKind,
};
use lumen_core::{Error, Result, content_hash, now_ms};
use rusqlite::{
    Connection, ErrorCode, OpenFlags, OptionalExtension, Row, TransactionBehavior, params,
};

use crate::alive::{self, Alive};
use crate::learning::nominate;
use crate::new_id;
use crate::records::*;
use crate::upgrade;
use crate::workspace::{DEFAULT_PROJECT, ProjectAccess, link};

pub(crate) const SCHEMA: &str = include_str!("../../../migrations/sqlite/0001_init.sql");
pub(crate) const MIGRATIONS: [(i64, &str); 39] = [
    (
        2,
        include_str!("../../../migrations/sqlite/0002_revisions.sql"),
    ),
    (
        3,
        include_str!("../../../migrations/sqlite/0003_symbols.sql"),
    ),
    (
        4,
        include_str!("../../../migrations/sqlite/0004_validity.sql"),
    ),
    (
        5,
        include_str!("../../../migrations/sqlite/0005_chunk_revisions.sql"),
    ),
    (
        6,
        include_str!("../../../migrations/sqlite/0006_access.sql"),
    ),
    (
        7,
        include_str!("../../../migrations/sqlite/0007_answer_status.sql"),
    ),
    (8, include_str!("../../../migrations/sqlite/0008_roles.sql")),
    (9, include_str!("../../../migrations/sqlite/0009_audit.sql")),
    (
        10,
        include_str!("../../../migrations/sqlite/0010_leases.sql"),
    ),
    (
        11,
        include_str!("../../../migrations/sqlite/0011_learning.sql"),
    ),
    (
        12,
        include_str!("../../../migrations/sqlite/0012_review.sql"),
    ),
    (
        13,
        include_str!("../../../migrations/sqlite/0013_labels.sql"),
    ),
    (
        14,
        include_str!("../../../migrations/sqlite/0014_difficulty_bands.sql"),
    ),
    (
        15,
        include_str!("../../../migrations/sqlite/0015_champions.sql"),
    ),
    (
        16,
        include_str!("../../../migrations/sqlite/0016_memory.sql"),
    ),
    (
        17,
        include_str!("../../../migrations/sqlite/0017_rerank.sql"),
    ),
    (
        18,
        include_str!("../../../migrations/sqlite/0018_share.sql"),
    ),
    (
        19,
        include_str!("../../../migrations/sqlite/0019_shadow.sql"),
    ),
    (
        20,
        include_str!("../../../migrations/sqlite/0020_repair.sql"),
    ),
    (
        21,
        include_str!("../../../migrations/sqlite/0021_adapter_export.sql"),
    ),
    (
        22,
        include_str!("../../../migrations/sqlite/0022_workspace.sql"),
    ),
    (
        23,
        include_str!("../../../migrations/sqlite/0023_conversations.sql"),
    ),
    (
        24,
        include_str!("../../../migrations/sqlite/0024_connections.sql"),
    ),
    (
        25,
        include_str!("../../../migrations/sqlite/0025_outputs.sql"),
    ),
    (
        26,
        include_str!("../../../migrations/sqlite/0026_sources.sql"),
    ),
    (
        27,
        include_str!("../../../migrations/sqlite/0027_evidence_core.sql"),
    ),
    (
        28,
        include_str!("../../../migrations/sqlite/0028_facts.sql"),
    ),
    (
        29,
        include_str!("../../../migrations/sqlite/0029_actions.sql"),
    ),
    (
        30,
        include_str!("../../../migrations/sqlite/0030_output_origin.sql"),
    ),
    (
        31,
        include_str!("../../../migrations/sqlite/0031_search_index.sql"),
    ),
    (
        32,
        include_str!("../../../migrations/sqlite/0032_tool_servers.sql"),
    ),
    (
        33,
        include_str!("../../../migrations/sqlite/0033_usage.sql"),
    ),
    (
        34,
        include_str!("../../../migrations/sqlite/0034_repositories.sql"),
    ),
    (
        35,
        include_str!("../../../migrations/sqlite/0035_learning_scope.sql"),
    ),
    (
        36,
        include_str!("../../../migrations/sqlite/0036_imported_projects.sql"),
    ),
    (
        37,
        include_str!("../../../migrations/sqlite/0037_scheduled_tasks.sql"),
    ),
    (
        38,
        include_str!("../../../migrations/sqlite/0038_agent_tasks.sql"),
    ),
    (
        39,
        include_str!("../../../migrations/sqlite/0039_imported_messages.sql"),
    ),
    (
        40,
        include_str!("../../../migrations/sqlite/0040_repo_tasks.sql"),
    ),
];
const LEASE_MS: i64 = 60_000;
pub(crate) const OWNERS_DIR: &str = "owners";
const RETENTION_EVERY_MS: i64 = 3_600_000;
pub(crate) const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const READERS: usize = 4;

pub type ReplacedChunks = (Vec<u64>, Vec<(u64, Chunk)>);

#[derive(Debug, Default)]
pub struct Replay {
    pub hidden: HashSet<u64>,
    pub chunks: Vec<(u64, Chunk)>,
}

pub struct Store {
    conns: Vec<Mutex<Connection>>,
    next: AtomicUsize,
    pub(crate) owner: String,
    pub(crate) host: String,
    owners: PathBuf,
    _alive: Option<Alive>,
    pub(crate) retention_days: AtomicU32,
}

fn host_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::fs::read_to_string("/proc/sys/kernel/hostname").ok())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentChange {
    Inserted,
    Updated,
    Unchanged,
}

pub(crate) fn db(e: rusqlite::Error) -> Error {
    Error::Storage(e.to_string())
}

pub(crate) fn to_json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

fn parse<T: serde::de::DeserializeOwned + Default>(s: &str) -> T {
    serde_json::from_str(s).unwrap_or_default()
}

pub(crate) fn open(path: &Path) -> Result<Connection> {
    let mut conn = Connection::open(path).map_err(db)?;
    conn.busy_timeout(BUSY_TIMEOUT).map_err(db)?;
    conn.set_transaction_behavior(TransactionBehavior::Immediate);
    write_ahead(&conn)?;
    conn.execute_batch(
        "PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;",
    )
    .map_err(db)?;
    Ok(conn)
}

fn write_ahead(conn: &Connection) -> Result<()> {
    let started = std::time::Instant::now();
    loop {
        match conn.execute_batch("PRAGMA journal_mode=WAL;") {
            Err(e) if busy(&e) && started.elapsed() < BUSY_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(10));
            }
            done => return done.map_err(db),
        }
    }
}

pub(crate) fn busy(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
    )
}

pub(crate) fn insert_trace_row(conn: &Connection, t: &TraceRecord) -> Result<()> {
    let written = conn.execute(
            "INSERT OR REPLACE INTO traces (id, collection_id, index_id, kind, origin, query, answer, abstained, confidence,
             coverage, top_score, generator, timings, hits, sources, claims, abstain, created_at, status, shown_answer, repairs, completeness_note)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22
             WHERE NOT EXISTS (SELECT 1 FROM app_settings s, json_each(s.value) j WHERE s.key = ?23 AND j.value = ?2)",
            params![
                t.id,
                t.collection_id,
                t.index_id,
                t.kind,
                t.origin,
                t.query,
                t.answer,
                t.abstained,
                t.confidence,
                t.coverage,
                t.top_score,
                t.generator,
                to_json(&t.timings),
                to_json(&t.hits),
                to_json(&t.sources),
                to_json(&t.claims),
                t.abstain.as_ref().map(to_json),
                t.created_at,
                t.status.map(|s| s.as_str()),
                t.shown_answer,
                (!t.repairs.is_empty()).then(|| to_json(&t.repairs)),
                t.completeness_note,
                crate::erase_project::ERASED_COLLECTIONS
            ],
        )
        .map_err(db)?;
    if written == 0 {
        return Err(Error::NotFound("the collection was erased".into()));
    }
    Ok(())
}

pub(crate) const COLLECTION_SQL: &str = "SELECT c.id, c.name, c.llm_policy, c.default_index_id, c.created_at,
    (SELECT COUNT(*) FROM documents d WHERE d.collection_id = c.id AND d.removed_at IS NULL), c.read_groups FROM collections c";
const KEY_SQL: &str =
    "SELECT id, name, prefix, revoked, last_used_at, created_at, groups, role FROM api_keys";
pub(crate) fn upsert_document_in(
    tx: &Connection,
    collection_id: &str,
    doc: &SourceDoc,
    overrides: &Validity,
) -> Result<(String, DocumentChange)> {
    let hash = content_hash(&doc.text);
    let char_len = doc.text.chars().count() as i64;
    let validity = overrides.clone().or(front_matter(&doc.text));
    let now = now_ms();
    let existing: Option<(String, String, u32)> = tx
                .query_row(
                    "SELECT id, content_hash, revision FROM documents WHERE collection_id = ?1 AND uri = ?2",
                    params![collection_id, doc.uri],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(db)?;
    if let Some((id, _, _)) = &existing {
        tx.execute(
            "UPDATE documents SET removed_at = NULL WHERE id = ?1 AND removed_at IS NOT NULL",
            [id],
        )
        .map_err(db)?;
    }
    let (id, revision, change) = match existing {
        Some((id, h, revision)) if h == hash => {
            tx.execute(
                        "UPDATE documents SET valid_from = ?2, valid_until = ?3, supersedes = ?4 WHERE id = ?1",
                        params![id, validity.valid_from, validity.valid_until, validity.supersedes],
                    )
                    .map_err(db)?;
            (id, revision, DocumentChange::Unchanged)
        }
        Some((id, _, revision)) => {
            tx.execute(
                        "UPDATE documents SET title = ?2, kind = ?3, language = ?4, content_hash = ?5, text = ?6,
                         char_len = ?7, updated_at = ?8, revision = ?9, valid_from = ?10, valid_until = ?11,
                         supersedes = ?12 WHERE id = ?1",
                        params![
                            id,
                            doc.title,
                            doc.kind.as_str(),
                            doc.language,
                            hash,
                            doc.text,
                            char_len,
                            now,
                            revision + 1,
                            validity.valid_from,
                            validity.valid_until,
                            validity.supersedes
                        ],
                    )
                    .map_err(db)?;
            (id, revision + 1, DocumentChange::Updated)
        }
        None => {
            let id = new_id();
            tx.execute(
                        "INSERT INTO documents (id, collection_id, uri, title, kind, language, content_hash, text, char_len, updated_at,
                         revision, valid_from, valid_until, supersedes)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?12, ?13)",
                        params![
                            id,
                            collection_id,
                            doc.uri,
                            doc.title,
                            doc.kind.as_str(),
                            doc.language,
                            hash,
                            doc.text,
                            char_len,
                            now,
                            validity.valid_from,
                            validity.valid_until,
                            validity.supersedes
                        ],
                    )
                    .map_err(db)?;
            (id, 1, DocumentChange::Inserted)
        }
    };
    if change != DocumentChange::Unchanged {
        tx.execute(
                    "INSERT OR REPLACE INTO document_revisions (document_id, revision, content_hash, text, char_len, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![id, revision, hash, doc.text, char_len, now],
                )
                .map_err(db)?;
    }
    if change == DocumentChange::Updated {
        crate::evidence::follow_revision(tx, &id, revision, &doc.text, now)?;
        crate::fact::follow_revision(tx, &id, revision, &doc.text, now)?;
    }
    Ok((id, change))
}

const DOCUMENT_SQL: &str = "SELECT id, collection_id, uri, title, kind, language, content_hash, char_len, updated_at, revision,
    valid_from, valid_until, supersedes FROM documents";
const INDEX_SQL: &str = "SELECT i.id, i.collection_id, i.chunker, i.chunker_hash, i.embedder, i.backend, i.dim, i.status,
    i.created_at, (SELECT COUNT(*) FROM chunks c WHERE c.index_id = i.id), COALESCE(json_extract(i.config, '$.name'), '') FROM indexes i";
const CHUNK_SQL: &str = "SELECT pk, index_id, document_id, ordinal, start, \"end\", heading_path, text, tokens, revision FROM chunks";
const TRACE_SQL: &str = "SELECT id, collection_id, index_id, kind, origin, query, answer, abstained, confidence, coverage,
    top_score, generator, timings, hits, sources, claims, abstain, created_at, status, shown_answer, repairs, completeness_note FROM traces";
const JOB_SQL: &str =
    "SELECT id, kind, collection_id, status, progress, message, created_at, updated_at FROM jobs";
const CASE_SQL: &str = "SELECT id, eval_set_id, question, answer, gold_spans, anchors, kind, source, split, stale, review,
    trace_id, created_at FROM eval_cases";

pub(crate) fn collection_row(r: &Row) -> rusqlite::Result<Collection> {
    Ok(Collection {
        id: r.get(0)?,
        name: r.get(1)?,
        llm_policy: LlmPolicy::parse(&r.get::<_, String>(2)?),
        default_index_id: r.get(3)?,
        created_at: r.get(4)?,
        document_count: r.get(5)?,
        read_groups: parse(&r.get::<_, String>(6)?),
    })
}

fn key_row(r: &Row) -> rusqlite::Result<ApiKey> {
    Ok(ApiKey {
        id: r.get(0)?,
        name: r.get(1)?,
        prefix: r.get(2)?,
        revoked: r.get(3)?,
        last_used_at: r.get(4)?,
        created_at: r.get(5)?,
        groups: parse(&r.get::<_, String>(6)?),
        role: r.get::<_, String>(7)?.parse().unwrap_or_default(),
    })
}

pub fn normalize_groups(groups: &[String]) -> Result<Vec<String>> {
    let mut out: Vec<String> = groups
        .iter()
        .flat_map(|g| g.split(','))
        .map(|g| g.trim().to_string())
        .filter(|g| !g.is_empty())
        .collect();
    if let Some(bad) = out.iter().find(|g| {
        g.len() > 64
            || !(g.as_str() == "*"
                || g.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
    }) {
        return Err(Error::Invalid(format!(
            "group `{bad}` must be `*` or 1-64 characters of letters, digits, '-', '_' or '.'"
        )));
    }
    out.sort();
    out.dedup();
    Ok(out)
}

fn document_row(r: &Row) -> rusqlite::Result<Document> {
    Ok(Document {
        id: r.get(0)?,
        collection_id: r.get(1)?,
        uri: r.get(2)?,
        title: r.get(3)?,
        kind: DocKind::parse(&r.get::<_, String>(4)?),
        language: r.get(5)?,
        content_hash: r.get(6)?,
        char_len: r.get::<_, i64>(7)? as usize,
        updated_at: r.get(8)?,
        revision: r.get(9)?,
        validity: Validity {
            valid_from: r.get(10)?,
            valid_until: r.get(11)?,
            supersedes: r.get(12)?,
        },
    })
}

fn index_row(r: &Row) -> rusqlite::Result<IndexInfo> {
    Ok(IndexInfo {
        id: r.get(0)?,
        collection_id: r.get(1)?,
        chunker: r.get(2)?,
        chunker_hash: r.get(3)?,
        embedder: r.get(4)?,
        backend: r.get(5)?,
        dim: r.get::<_, i64>(6)? as usize,
        status: IndexStatus::parse(&r.get::<_, String>(7)?),
        created_at: r.get(8)?,
        chunk_count: r.get(9)?,
        pipeline: r.get(10)?,
        outdated: false,
    })
}

fn chunk_row(r: &Row) -> rusqlite::Result<(u64, Chunk)> {
    let pk: i64 = r.get(0)?;
    Ok((
        pk as u64,
        Chunk {
            id: pk.to_string(),
            index_id: r.get(1)?,
            document_id: r.get(2)?,
            revision: r.get(9)?,
            ordinal: r.get(3)?,
            start: r.get::<_, i64>(4)? as usize,
            end: r.get::<_, i64>(5)? as usize,
            heading_path: parse(&r.get::<_, String>(6)?),
            text: r.get(7)?,
            tokens: r.get::<_, i64>(8)? as usize,
        },
    ))
}

fn trace_row(r: &Row) -> rusqlite::Result<TraceRecord> {
    Ok(TraceRecord {
        id: r.get(0)?,
        collection_id: r.get(1)?,
        index_id: r.get(2)?,
        kind: r.get(3)?,
        origin: r.get(4)?,
        query: r.get(5)?,
        answer: r.get(6)?,
        abstained: r.get(7)?,
        confidence: r.get(8)?,
        coverage: r.get(9)?,
        top_score: r.get(10)?,
        generator: r.get(11)?,
        timings: parse(&r.get::<_, String>(12)?),
        hits: parse(&r.get::<_, String>(13)?),
        sources: parse(&r.get::<_, String>(14)?),
        claims: parse(&r.get::<_, String>(15)?),
        abstain: r
            .get::<_, Option<String>>(16)?
            .and_then(|s| serde_json::from_str(&s).ok()),
        created_at: r.get(17)?,
        status: status(r.get(18)?),
        shown_answer: r.get(19)?,
        repairs: r
            .get::<_, Option<String>>(20)?
            .map(|s| parse(&s))
            .unwrap_or_default(),
        completeness_note: r.get(21)?,
    })
}

fn status(value: Option<String>) -> Option<lumen_core::events::AnswerStatus> {
    value.and_then(|v| lumen_core::events::AnswerStatus::parse(&v))
}

fn job_row(r: &Row) -> rusqlite::Result<Job> {
    Ok(Job {
        id: r.get(0)?,
        kind: r.get(1)?,
        collection_id: r.get(2)?,
        status: r.get(3)?,
        progress: r.get(4)?,
        message: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

fn case_row(r: &Row) -> rusqlite::Result<EvalCase> {
    Ok(EvalCase {
        id: r.get(0)?,
        eval_set_id: r.get(1)?,
        question: r.get(2)?,
        answer: r.get(3)?,
        gold_spans: parse(&r.get::<_, String>(4)?),
        anchors: parse(&r.get::<_, String>(5)?),
        kind: r.get(6)?,
        source: r.get(7)?,
        split: r.get(8)?,
        stale: r.get(9)?,
        review: r.get(10)?,
        trace_id: r.get(11)?,
        created_at: r.get(12)?,
    })
}

fn run_row(r: &Row) -> rusqlite::Result<RunResult> {
    let value = |i: usize| -> rusqlite::Result<serde_json::Value> {
        Ok(r.get::<_, Option<String>>(i)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default())
    };
    Ok(RunResult {
        id: r.get(0)?,
        experiment_id: r.get(1)?,
        config_name: r.get(2)?,
        config: value(3)?,
        metrics: value(4)?,
        intervals: value(5)?,
        latency_p50_ms: r.get(6)?,
        latency_p95_ms: r.get(7)?,
        cost: r.get(8)?,
        per_case: r
            .get::<_, Option<String>>(9)?
            .and_then(|s| serde_json::from_str(&s).ok()),
        created_at: r.get(10)?,
    })
}

const SYMBOL_SQL: &str = "SELECT name, kind, start, head_end, end FROM symbols";

fn symbol_row(r: &Row) -> rusqlite::Result<Symbol> {
    Ok(Symbol {
        name: r.get(0)?,
        kind: SymbolKind::parse(&r.get::<_, String>(1)?),
        start: r.get::<_, i64>(2)? as usize,
        head_end: r.get::<_, i64>(3)? as usize,
        end: r.get::<_, i64>(4)? as usize,
    })
}

pub(crate) fn collect<T>(rows: impl Iterator<Item = rusqlite::Result<T>>) -> Result<Vec<T>> {
    rows.collect::<rusqlite::Result<Vec<T>>>().map_err(db)
}

pub(crate) fn readable<T>(row: rusqlite::Result<T>) -> Result<Option<T>> {
    use rusqlite::Error::{
        FromSqlConversionFailure, IntegralValueOutOfRange, InvalidColumnType, Utf8Error,
    };
    match row.optional() {
        Err(
            error @ (FromSqlConversionFailure(..)
            | IntegralValueOutOfRange(..)
            | InvalidColumnType(..)
            | Utf8Error(..)),
        ) => {
            tracing::warn!(%error, "a stored row cannot be read and is left out");
            Ok(None)
        }
        row => row.map_err(db),
    }
}

fn silent_owners(conn: &Connection, since: i64) -> Result<Vec<String>> {
    let mut stmt = conn
        .prepare(
            "SELECT owner_id FROM jobs
             WHERE status IN ('queued', 'running') AND owner_id IS NOT NULL AND COALESCE(heartbeat_at, 0) < ?1
             UNION
             SELECT owner_id FROM indexes
             WHERE status = 'building' AND owner_id IS NOT NULL AND COALESCE(heartbeat_at, 0) < ?1
             UNION
             SELECT owner_id FROM messages
             WHERE status = 'streaming' AND owner_id IS NOT NULL AND COALESCE(heartbeat_at, 0) < ?1
             UNION
             SELECT owner_id FROM agent_tasks
             WHERE state = 'running' AND heartbeat_at < ?1",
        )
        .map_err(db)?;
    collect(stmt.query_map([since], |r| r.get(0)).map_err(db)?)
}

fn owners_dir(db_path: &Path) -> PathBuf {
    db_path.with_file_name(OWNERS_DIR)
}

fn holding(owners: &Path, id: &str) -> Option<Alive> {
    Alive::hold(owners, id)
        .inspect_err(
            |error| tracing::warn!(%error, "no lock file, so a clock change can end running work"),
        )
        .ok()
}

impl Store {
    pub fn hold(&self, id: &str) -> Option<Alive> {
        holding(&self.owners, id)
    }

    pub(crate) fn held(&self, id: &str) -> bool {
        alive::held(&self.owners, id)
    }

    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        upgrade::refuse_newer(path)?;
        let writer = open(path)?;
        upgrade::run(&writer, path)?;
        let mut conns = vec![Mutex::new(writer)];
        for _ in 0..READERS {
            conns.push(Mutex::new(open(path)?));
        }
        let owner = new_id();
        let owners = owners_dir(path);
        alive::sweep(&owners);
        let store = Self {
            conns,
            next: AtomicUsize::new(0),
            _alive: holding(&owners, &owner),
            owner,
            owners,
            host: host_name(),
            retention_days: AtomicU32::new(0),
        };
        store.expire_leases(now_ms())?;
        Ok(store)
    }

    pub fn open_read_only(path: &Path) -> Result<Self> {
        let mut conns = Vec::with_capacity(1 + READERS);
        for _ in 0..=READERS {
            let conn =
                Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(db)?;
            conn.busy_timeout(BUSY_TIMEOUT).map_err(db)?;
            conns.push(Mutex::new(conn));
        }
        let version = upgrade::version(&conns[0].lock().unwrap_or_else(|e| e.into_inner()))?;
        upgrade::known(version, path)?;
        let latest = upgrade::LATEST;
        if version < latest {
            return Err(Error::Invalid(format!(
                "{} has schema version {version}, older than {latest}; run lumen serve once",
                path.display()
            )));
        }
        Ok(Self {
            conns,
            next: AtomicUsize::new(0),
            owner: new_id(),
            owners: owners_dir(path),
            _alive: None,
            host: host_name(),
            retention_days: AtomicU32::new(0),
        })
    }

    pub fn close(&self) -> Result<()> {
        self.write()
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(db)?;
        for conn in self.conns.iter().rev() {
            let mut held = conn.lock().unwrap_or_else(|e| e.into_inner());
            let open = std::mem::replace(&mut *held, Connection::open_in_memory().map_err(db)?);
            open.close().map_err(|(_, e)| db(e))?;
        }
        Ok(())
    }

    pub fn keep_leases(store: &Arc<Self>, every: Duration) {
        let store = Arc::downgrade(store);
        std::thread::spawn(move || {
            let mut pruned_at = now_ms();
            loop {
                std::thread::sleep(every);
                let Some(store) = store.upgrade() else {
                    break;
                };
                let now = now_ms();
                let _ = store.renew_leases(now);
                let _ = store.expire_leases(now);
                if now - pruned_at >= RETENTION_EVERY_MS && store.apply_retention(now).is_ok() {
                    pruned_at = now;
                }
            }
        });
    }

    pub fn renew_leases(&self, now: i64) -> Result<()> {
        self.renew(&self.write(), &self.owner, now)
    }

    fn renew(&self, conn: &Connection, owner: &str, now: i64) -> Result<()> {
        conn.execute(
            "UPDATE jobs SET heartbeat_at = ?1 WHERE owner_id = ?2 AND status IN ('queued', 'running')",
            params![now, owner],
        )
        .map_err(db)?;
        conn.execute(
            "UPDATE indexes SET heartbeat_at = ?1 WHERE owner_id = ?2 AND status = 'building'",
            params![now, owner],
        )
        .map_err(db)?;
        conn.execute(
            "UPDATE messages SET heartbeat_at = ?1 WHERE owner_id = ?2 AND status = 'streaming'",
            params![now, owner],
        )
        .map_err(db)?;
        conn.execute(
            "UPDATE agent_tasks SET heartbeat_at = ?1 WHERE owner_id = ?2 AND state = 'running'",
            params![now, owner],
        )
        .map_err(db)?;
        Ok(())
    }

    pub fn expire_leases(&self, now: i64) -> Result<usize> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        tx.execute(
            "UPDATE jobs SET heartbeat_at = ?1 WHERE status IN ('queued', 'running') AND heartbeat_at > ?1",
            [now],
        )
        .map_err(db)?;
        tx.execute(
            "UPDATE indexes SET heartbeat_at = ?1 WHERE status = 'building' AND heartbeat_at > ?1",
            [now],
        )
        .map_err(db)?;
        tx.execute(
            "UPDATE messages SET heartbeat_at = ?1 WHERE status = 'streaming' AND heartbeat_at > ?1",
            [now],
        )
        .map_err(db)?;
        tx.execute(
            "UPDATE agent_tasks SET heartbeat_at = ?1 WHERE state = 'running' AND heartbeat_at > ?1",
            [now],
        )
        .map_err(db)?;
        for owner in silent_owners(&tx, now - LEASE_MS)? {
            if self.held(&owner) {
                self.renew(&tx, &owner, now)?;
            }
        }
        let jobs = tx
            .execute(
                "UPDATE jobs SET status = 'interrupted', updated_at = ?1,
                 message = 'interrupted: ' || COALESCE('process ' || pid || ' on ' || host, 'its owner')
                     || ' stopped renewing the lease; run the ingest again'
                 WHERE status IN ('queued', 'running') AND COALESCE(heartbeat_at, 0) < ?2",
                params![now, now - LEASE_MS],
            )
            .map_err(db)?;
        let indexes = tx
            .execute(
                "UPDATE indexes SET status = 'interrupted'
                 WHERE status = 'building' AND COALESCE(heartbeat_at, 0) < ?1",
                [now - LEASE_MS],
            )
            .map_err(db)?;
        let messages = tx
            .execute(
                "UPDATE messages SET status = 'stopped', updated_at = ?1
                 WHERE status = 'streaming' AND COALESCE(heartbeat_at, 0) < ?2",
                params![now, now - LEASE_MS],
            )
            .map_err(db)?;
        let tasks = tx
            .execute(
                "UPDATE agent_tasks SET state = 'interrupted', updated_at = ?1, ended_at = ?1
                 WHERE state = 'running' AND heartbeat_at < ?2",
                params![now, now - LEASE_MS],
            )
            .map_err(db)?;
        let actions = self.settle_actions(&tx, now)?;
        tx.commit().map_err(db)?;
        Ok(jobs + indexes + messages + tasks + actions)
    }

    pub fn abandon_job(&self, id: &str) -> Result<()> {
        self.write()
            .execute(
                "UPDATE jobs SET status = 'interrupted', updated_at = ?3,
                 message = 'interrupted: the task stopped before it finished; run the ingest again'
                 WHERE id = ?1 AND owner_id = ?2 AND status IN ('queued', 'running')",
                params![id, self.owner, now_ms()],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn abandon_index(&self, id: &str) -> Result<()> {
        self.write()
            .execute(
                "UPDATE indexes SET status = 'interrupted'
                 WHERE id = ?1 AND owner_id = ?2 AND status = 'building'",
                params![id, self.owner],
            )
            .map_err(db)?;
        Ok(())
    }

    pub(crate) fn write(&self) -> MutexGuard<'_, Connection> {
        self.conns[0].lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn read(&self) -> MutexGuard<'_, Connection> {
        for _ in 0..READERS {
            let i = 1 + self.next.fetch_add(1, Ordering::Relaxed) % READERS;
            if let Ok(guard) = self.conns[i].try_lock() {
                return guard;
            }
        }
        let i = 1 + self.next.fetch_add(1, Ordering::Relaxed) % READERS;
        self.conns[i].lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn create_collection(&self, name: &str, policy: LlmPolicy) -> Result<Collection> {
        self.create_collection_for(name, policy, &[])
    }

    pub fn create_collection_for(
        &self,
        name: &str,
        policy: LlmPolicy,
        read_groups: &[String],
    ) -> Result<Collection> {
        if let Some(existing) = self.collection(name)? {
            return Ok(existing);
        }
        let groups = normalize_groups(read_groups)?;
        let id = new_id();
        {
            let mut conn = self.write();
            let tx = conn.transaction().map_err(db)?;
            let added = tx
                .execute(
                    "INSERT INTO collections (id, name, llm_policy, created_at, read_groups)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(name) DO NOTHING",
                    params![id, name, policy.as_str(), now_ms(), to_json(&groups)],
                )
                .map_err(db)?;
            if added > 0 {
                link(&tx, DEFAULT_PROJECT, &id, ProjectAccess::Write)?;
            }
            tx.commit().map_err(db)?;
        }
        self.collection(name)?
            .ok_or_else(|| Error::Storage("collection vanished".into()))
    }

    pub fn collection(&self, id_or_name: &str) -> Result<Option<Collection>> {
        self.read()
            .query_row(
                &format!("{COLLECTION_SQL} WHERE c.id = ?1 OR c.name = ?1"),
                [id_or_name],
                collection_row,
            )
            .optional()
            .map_err(db)
    }

    pub fn collections(&self) -> Result<Vec<Collection>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!("{COLLECTION_SQL} ORDER BY c.created_at"))
            .map_err(db)?;
        collect(stmt.query_map([], collection_row).map_err(db)?)
    }

    pub fn set_default_index(&self, collection_id: &str, index_id: &str) -> Result<()> {
        self.write()
            .execute(
                "UPDATE collections SET default_index_id = ?2 WHERE id = ?1",
                params![collection_id, index_id],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn set_policy(&self, collection_id: &str, policy: LlmPolicy) -> Result<()> {
        self.write()
            .execute(
                "UPDATE collections SET llm_policy = ?2 WHERE id = ?1",
                params![collection_id, policy.as_str()],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn upsert_document(
        &self,
        collection_id: &str,
        doc: &SourceDoc,
    ) -> Result<(Document, DocumentChange)> {
        self.upsert_dated(collection_id, doc, &Validity::default())
    }

    pub fn upsert_dated(
        &self,
        collection_id: &str,
        doc: &SourceDoc,
        overrides: &Validity,
    ) -> Result<(Document, DocumentChange)> {
        let (id, change) = {
            let mut conn = self.write();
            let tx = conn.transaction().map_err(db)?;
            let written = upsert_document_in(&tx, collection_id, doc, overrides)?;
            tx.commit().map_err(db)?;
            written
        };
        let document = self
            .document(&id)?
            .ok_or_else(|| Error::Storage("document vanished".into()))?;
        Ok((document, change))
    }

    pub fn document(&self, id: &str) -> Result<Option<Document>> {
        self.read()
            .query_row(&format!("{DOCUMENT_SQL} WHERE id = ?1"), [id], document_row)
            .optional()
            .map_err(db)
    }

    pub fn document_text(&self, id: &str) -> Result<Option<String>> {
        self.read()
            .query_row("SELECT text FROM documents WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db)
    }

    pub fn current_document_text(&self, id: &str) -> Result<Option<String>> {
        self.read()
            .query_row(
                "SELECT text FROM documents WHERE id = ?1 AND removed_at IS NULL",
                [id],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)
    }

    pub fn document_text_at(&self, id: &str, revision: u32) -> Result<Option<String>> {
        self.read()
            .query_row(
                "SELECT text FROM document_revisions WHERE document_id = ?1 AND revision = ?2",
                params![id, revision],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)
    }

    pub fn documents_containing(
        &self,
        collection_id: &str,
        needle: &str,
    ) -> Result<Vec<(String, String)>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare_cached(
                "SELECT uri, text FROM documents WHERE collection_id = ?1 AND removed_at IS NULL AND instr(text, ?2) > 0",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![collection_id, needle], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(db)?,
        )
    }

    pub fn release_notes(&self, collection_id: &str) -> Result<Vec<String>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare_cached(
                "SELECT text FROM documents WHERE collection_id = ?1 AND removed_at IS NULL
                 AND (lower(uri) LIKE '%changelog%' OR lower(uri) LIKE '%releases%'
                      OR lower(uri) LIKE '%history%' OR lower(uri) LIKE '%news%')",
            )
            .map_err(db)?;
        collect(stmt.query_map([collection_id], |r| r.get(0)).map_err(db)?)
    }

    pub fn dated(&self, collection_id: &str, as_of: Option<i64>) -> Result<Vec<Dated>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare_cached(
                "SELECT d.id, d.uri, d.valid_from, d.valid_until, d.supersedes,
                 COALESCE((SELECT MIN(r.created_at) FROM document_revisions r WHERE r.document_id = d.id), d.updated_at) AS seen
                 FROM documents d WHERE d.collection_id = ?1 AND (d.removed_at IS NULL OR d.removed_at > ?2)
                 AND (d.valid_from IS NOT NULL OR d.valid_until IS NOT NULL OR d.supersedes IS NOT NULL
                      OR (?2 IS NOT NULL AND seen > ?2))",
            )
            .map_err(db)?;
        stmt.query_map(params![collection_id, as_of], |r| {
            Ok(Dated {
                document_id: r.get(0)?,
                uri: r.get(1)?,
                validity: Validity {
                    valid_from: r.get(2)?,
                    valid_until: r.get(3)?,
                    supersedes: r.get(4)?,
                },
                first_seen: r.get(5)?,
            })
        })
        .map_err(db)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(db)
    }

    pub fn first_added(&self, id: &str) -> Result<Option<i64>> {
        self.read()
            .query_row(
                "SELECT MIN(created_at) FROM document_revisions WHERE document_id = ?1",
                [id],
                |r| r.get(0),
            )
            .map_err(db)
    }

    pub fn document_revisions(&self, id: &str) -> Result<Vec<DocumentRevision>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT document_id, revision, content_hash, char_len, created_at FROM document_revisions
                 WHERE document_id = ?1 ORDER BY revision",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([id], |r| {
                Ok(DocumentRevision {
                    document_id: r.get(0)?,
                    revision: r.get(1)?,
                    content_hash: r.get(2)?,
                    char_len: r.get::<_, i64>(3)? as usize,
                    created_at: r.get(4)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn prune_revisions(&self, superseded_before: i64) -> Result<usize> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let pruned = tx
            .execute(
                "DELETE FROM document_revisions AS r
                 WHERE r.revision < (SELECT d.revision FROM documents d WHERE d.id = r.document_id)
                 AND (SELECT MIN(n.created_at) FROM document_revisions n
                      WHERE n.document_id = r.document_id AND n.revision > r.revision) < ?1
                 AND NOT EXISTS (SELECT 1 FROM eval_cases c, json_each(c.gold_spans) g
                      WHERE json_extract(g.value, '$.document_id') = r.document_id
                      AND json_extract(g.value, '$.revision') = r.revision)
                 AND NOT EXISTS (SELECT 1 FROM traces t, json_each(t.sources) s
                      WHERE json_extract(s.value, '$.document_id') = r.document_id
                      AND COALESCE(json_extract(s.value, '$.revision'), 1) = r.revision)",
                [superseded_before],
            )
            .map_err(db)?;
        tx.execute(
            "DELETE FROM chunk_revisions AS c WHERE NOT EXISTS (SELECT 1 FROM document_revisions r
             WHERE r.document_id = c.document_id AND r.revision = c.revision)",
            [],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(pruned)
    }

    pub fn replay(&self, index_id: &str, collection_id: &str, as_of: i64) -> Result<Replay> {
        let conn = self.read();
        let mut stmt = conn
            .prepare_cached(
                "WITH live AS (SELECT d.id AS document_id,
                     (SELECT MAX(r.revision) FROM document_revisions r WHERE r.document_id = d.id AND r.created_at <= ?3) AS revision
                     FROM documents d WHERE d.collection_id = ?2 AND (d.removed_at IS NULL OR d.removed_at > ?3))
                 SELECT c.pk, c.index_id, c.document_id, c.ordinal, c.start, c.\"end\", c.heading_path, c.text, c.tokens, c.revision
                 FROM chunk_revisions c JOIN live l ON l.document_id = c.document_id AND l.revision = c.revision
                 WHERE c.index_id = ?1 ORDER BY c.pk",
            )
            .map_err(db)?;
        let chunks = collect(
            stmt.query_map(params![index_id, collection_id, as_of], chunk_row)
                .map_err(db)?,
        )?;
        let documents: HashSet<&str> = chunks.iter().map(|(_, c)| c.document_id.as_str()).collect();
        let mut hidden = HashSet::new();
        let mut stmt = conn
            .prepare_cached("SELECT pk FROM chunks WHERE index_id = ?1 AND document_id = ?2")
            .map_err(db)?;
        for document_id in documents {
            let current: Vec<u64> = collect(
                stmt.query_map(params![index_id, document_id], |r| {
                    r.get::<_, i64>(0).map(|v| v as u64)
                })
                .map_err(db)?,
            )?;
            if current.is_empty() {
                let archived = chunks.iter().filter(|(_, c)| c.document_id == document_id);
                hidden.extend(archived.map(|(pk, _)| *pk));
            }
            hidden.extend(current);
        }
        Ok(Replay { hidden, chunks })
    }

    pub fn documents(&self, collection_id: &str) -> Result<Vec<Document>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{DOCUMENT_SQL} WHERE collection_id = ?1 AND removed_at IS NULL ORDER BY uri"
            ))
            .map_err(db)?;
        collect(stmt.query_map([collection_id], document_row).map_err(db)?)
    }

    pub fn find_or_create_index(
        &self,
        collection_id: &str,
        chunker: &str,
        embedder: &str,
        backend: &str,
        dim: usize,
        config: &serde_json::Value,
    ) -> Result<(IndexInfo, bool)> {
        let chunker_hash = content_hash(chunker)[..16].to_string();
        let same = format!(
            "{INDEX_SQL} WHERE i.collection_id = ?1 AND i.chunker_hash = ?2 AND i.embedder = ?3 AND i.backend = ?4"
        );
        let key = params![collection_id, chunker_hash, embedder, backend];
        let found = self
            .read()
            .query_row(&same, key, index_row)
            .optional()
            .map_err(db)?;
        if let Some(index) = found {
            return Ok((index, false));
        }
        let id = new_id();
        let created = self
            .write()
            .execute(
                "INSERT INTO indexes (id, collection_id, chunker, chunker_hash, embedder, backend, dim, status, config, created_at,
                 owner_id, host, pid, heartbeat_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'building', ?8, ?9, ?10, ?11, ?12, ?9)
                 ON CONFLICT(collection_id, chunker_hash, embedder, backend) DO NOTHING",
                params![id, collection_id, chunker, chunker_hash, embedder, backend, dim as i64, to_json(config), now_ms(),
                    self.owner, self.host, std::process::id()],
            )
            .map_err(db)?;
        let index = self
            .read()
            .query_row(&same, key, index_row)
            .optional()
            .map_err(db)?
            .ok_or_else(|| Error::Storage("index vanished".into()))?;
        Ok((index, created == 1))
    }

    pub fn index(&self, id: &str) -> Result<Option<IndexInfo>> {
        self.read()
            .query_row(&format!("{INDEX_SQL} WHERE i.id = ?1"), [id], index_row)
            .optional()
            .map_err(db)
    }

    pub fn index_config(&self, id: &str) -> Result<Option<serde_json::Value>> {
        let raw: Option<String> = self
            .read()
            .query_row("SELECT config FROM indexes WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db)?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn indexes(&self, collection_id: &str) -> Result<Vec<IndexInfo>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{INDEX_SQL} WHERE i.collection_id = ?1 ORDER BY i.created_at"
            ))
            .map_err(db)?;
        let mut indexes = collect(stmt.query_map([collection_id], index_row).map_err(db)?)?;
        let mut outdated = conn
            .prepare(
                "SELECT EXISTS(SELECT 1 FROM chunks c JOIN documents d ON d.id = c.document_id
                 WHERE c.index_id = ?1 AND c.revision <> d.revision)",
            )
            .map_err(db)?;
        for index in &mut indexes {
            index.outdated = outdated.query_row([&index.id], |r| r.get(0)).map_err(db)?;
        }
        Ok(indexes)
    }

    pub fn remove_index(&self, id: &str) -> Result<IndexInfo> {
        let info = self
            .index(id)?
            .ok_or_else(|| Error::NotFound(format!("index '{id}'")))?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let default_of: Option<String> = tx
            .query_row(
                "SELECT name FROM collections WHERE default_index_id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?;
        if let Some(name) = default_of {
            return Err(Error::Invalid(format!(
                "index '{id}' is the default index of collection '{name}'"
            )));
        }
        tx.execute("DELETE FROM indexes WHERE id = ?1", [id])
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(info)
    }

    pub fn set_index_status(&self, id: &str, status: IndexStatus) -> Result<()> {
        self.write()
            .execute(
                "UPDATE indexes SET status = ?2, owner_id = ?3, host = ?4, pid = ?5, heartbeat_at = ?6 WHERE id = ?1",
                params![id, status.as_str(), self.owner, self.host, std::process::id(), now_ms()],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn replace_chunks(
        &self,
        index_id: &str,
        document_id: &str,
        drafts: &[ChunkDraft],
    ) -> Result<ReplacedChunks> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let removed: Vec<u64> = {
            let mut stmt = tx
                .prepare(
                    "SELECT pk FROM chunks WHERE index_id = ?1 AND document_id = ?2
                     UNION ALL SELECT pk FROM chunk_revisions WHERE index_id = ?1 AND document_id = ?2
                     AND revision = (SELECT MAX(revision) FROM chunk_revisions WHERE index_id = ?1 AND document_id = ?2)",
                )
                .map_err(db)?;
            collect(
                stmt.query_map(params![index_id, document_id], |r| {
                    r.get::<_, i64>(0).map(|v| v as u64)
                })
                .map_err(db)?,
            )?
        };
        tx.execute(
            "INSERT OR IGNORE INTO chunk_revisions (pk, index_id, document_id, revision, ordinal, start, \"end\", heading_path, text, tokens)
             SELECT pk, index_id, document_id, revision, ordinal, start, \"end\", heading_path, text, tokens FROM chunks
             WHERE index_id = ?1 AND document_id = ?2 AND revision < (SELECT revision FROM documents WHERE id = ?2)",
            params![index_id, document_id],
        )
        .map_err(db)?;
        tx.execute(
            "DELETE FROM chunks WHERE index_id = ?1 AND document_id = ?2",
            params![index_id, document_id],
        )
        .map_err(db)?;
        let (revision, gone): (u32, bool) = tx
            .query_row(
                "SELECT revision, removed_at IS NOT NULL FROM documents WHERE id = ?1",
                [document_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(db)?;
        let drafts = if gone { &[] } else { drafts };
        if !gone {
            tx.execute(
                "DELETE FROM chunk_revisions WHERE index_id = ?1 AND document_id = ?2 AND revision = ?3",
                params![index_id, document_id, revision],
            )
            .map_err(db)?;
        }
        let mut inserted = Vec::with_capacity(drafts.len());
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO chunks (index_id, document_id, ordinal, start, \"end\", heading_path, text, tokens, revision)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )
                .map_err(db)?;
            for (ordinal, d) in drafts.iter().enumerate() {
                let tokens = lumen_core::text::token_count(&d.text);
                stmt.execute(params![
                    index_id,
                    document_id,
                    ordinal as i64,
                    d.start as i64,
                    d.end as i64,
                    to_json(&d.heading_path),
                    d.text,
                    tokens as i64,
                    revision
                ])
                .map_err(db)?;
                let pk = tx.last_insert_rowid() as u64;
                inserted.push((
                    pk,
                    Chunk {
                        id: pk.to_string(),
                        index_id: index_id.into(),
                        document_id: document_id.into(),
                        revision,
                        ordinal: ordinal as i64,
                        start: d.start,
                        end: d.end,
                        heading_path: d.heading_path.clone(),
                        text: d.text.clone(),
                        tokens,
                    },
                ));
            }
        }
        tx.commit().map_err(db)?;
        Ok((removed, inserted))
    }

    pub fn index_chunks(&self, index_id: &str) -> Result<Vec<u64>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT pk FROM chunks WHERE index_id = ?1")
            .map_err(db)?;
        collect(
            stmt.query_map([index_id], |r| r.get::<_, i64>(0).map(|pk| pk as u64))
                .map_err(db)?,
        )
    }

    pub fn current_chunks(&self, index_id: &str, document_id: &str) -> Result<Vec<u64>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT c.pk FROM chunks c JOIN documents d ON d.id = c.document_id
                 WHERE c.index_id = ?1 AND c.document_id = ?2 AND c.revision = d.revision
                 ORDER BY c.pk",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![index_id, document_id], |r| {
                r.get::<_, i64>(0).map(|pk| pk as u64)
            })
            .map_err(db)?,
        )
    }

    pub fn has_symbols(&self, document_id: &str, revision: u32) -> Result<bool> {
        self.read()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM symbol_scans WHERE document_id = ?1 AND revision = ?2)",
                params![document_id, revision],
                |r| r.get(0),
            )
            .map_err(db)
    }

    pub fn put_symbols(&self, document_id: &str, revision: u32, symbols: &[Symbol]) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        tx.execute(
            "DELETE FROM symbols WHERE document_id = ?1 AND revision = ?2",
            params![document_id, revision],
        )
        .map_err(db)?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO symbols (document_id, revision, name, kind, start, head_end, end)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )
                .map_err(db)?;
            for s in symbols {
                stmt.execute(params![
                    document_id,
                    revision,
                    s.name,
                    s.kind.as_str(),
                    s.start as i64,
                    s.head_end as i64,
                    s.end as i64
                ])
                .map_err(db)?;
            }
        }
        tx.execute(
            "INSERT OR IGNORE INTO symbol_scans (document_id, revision) VALUES (?1, ?2)",
            params![document_id, revision],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn symbols_within(
        &self,
        document_id: &str,
        revision: u32,
        (start, end): (usize, usize),
    ) -> Result<Vec<Symbol>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{SYMBOL_SQL} WHERE document_id = ?1 AND revision = ?2 AND start < ?4 AND end > ?3 ORDER BY start"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(
                params![document_id, revision, start as i64, end as i64],
                symbol_row,
            )
            .map_err(db)?,
        )
    }

    pub fn symbol_bodies(
        &self,
        collection_id: &str,
        name: &str,
        language: Option<&str>,
        limit: usize,
    ) -> Result<Vec<(String, u32, Symbol)>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT s.name, s.kind, s.start, s.head_end, s.end, s.document_id, s.revision
                 FROM symbols s JOIN documents d ON d.id = s.document_id AND d.revision = s.revision
                 WHERE d.collection_id = ?1 AND d.removed_at IS NULL AND s.name = ?2 AND s.kind = 'item' AND s.head_end < s.end
                   AND d.language IS ?4
                 ORDER BY s.end - s.start LIMIT ?3",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![collection_id, name, limit as i64, language], |r| {
                Ok((r.get(5)?, r.get(6)?, symbol_row(r)?))
            })
            .map_err(db)?,
        )
    }

    pub fn chunks_by_pks(&self, pks: &[u64]) -> Result<HashMap<u64, Chunk>> {
        if pks.is_empty() {
            return Ok(HashMap::new());
        }
        let list = pks
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!("{CHUNK_SQL} WHERE pk IN ({list})"))
            .map_err(db)?;
        Ok(collect(stmt.query_map([], chunk_row).map_err(db)?)?
            .into_iter()
            .collect())
    }

    pub fn chunk_spans(&self, pks: &[u64]) -> Result<HashMap<u64, (String, usize, usize)>> {
        if pks.is_empty() {
            return Ok(HashMap::new());
        }
        let list = pks
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT pk, document_id, start, \"end\" FROM chunks WHERE pk IN ({list})"
            ))
            .map_err(db)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)? as u64,
                    (
                        r.get(1)?,
                        r.get::<_, i64>(2)? as usize,
                        r.get::<_, i64>(3)? as usize,
                    ),
                ))
            })
            .map_err(db)?;
        Ok(collect(rows)?.into_iter().collect())
    }

    pub fn chunks_after(
        &self,
        index_id: &str,
        after: u64,
        limit: usize,
    ) -> Result<Vec<(u64, Chunk)>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{CHUNK_SQL} WHERE index_id = ?1 AND pk > ?2 ORDER BY pk LIMIT ?3"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(params![index_id, after as i64, limit as i64], chunk_row)
                .map_err(db)?,
        )
    }

    pub fn chunks_for_document(&self, index_id: &str, document_id: &str) -> Result<Vec<Chunk>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{CHUNK_SQL} WHERE index_id = ?1 AND document_id = ?2 ORDER BY ordinal"
            ))
            .map_err(db)?;
        Ok(collect(
            stmt.query_map(params![index_id, document_id], chunk_row)
                .map_err(db)?,
        )?
        .into_iter()
        .map(|(_, c)| c)
        .collect())
    }

    pub fn cached_vectors(
        &self,
        embedder: &str,
        hashes: &[String],
    ) -> Result<HashMap<String, Vec<f32>>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT vector FROM embedding_cache WHERE embedder = ?1 AND content_hash = ?2")
            .map_err(db)?;
        let mut out = HashMap::new();
        for h in hashes {
            if let Some(blob) = stmt
                .query_row(params![embedder, h], |r| r.get::<_, Vec<u8>>(0))
                .optional()
                .map_err(db)?
            {
                out.insert(
                    h.clone(),
                    blob.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|b| f32::from_le_bytes(*b))
                        .collect(),
                );
            }
        }
        Ok(out)
    }

    pub fn cache_vectors(&self, embedder: &str, items: &[(String, Vec<f32>)]) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        {
            let mut stmt = tx
                .prepare("INSERT OR REPLACE INTO embedding_cache (embedder, content_hash, vector) VALUES (?1, ?2, ?3)")
                .map_err(db)?;
            for (h, v) in items {
                let blob: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
                stmt.execute(params![embedder, h, blob]).map_err(db)?;
            }
        }
        tx.commit().map_err(db)
    }

    pub fn insert_trace(&self, t: &TraceRecord) -> Result<()> {
        insert_trace_row(&self.write(), t)
    }

    pub fn trace(&self, id: &str) -> Result<Option<TraceRecord>> {
        self.read()
            .query_row(&format!("{TRACE_SQL} WHERE id = ?1"), [id], trace_row)
            .optional()
            .map_err(db)
    }

    pub fn traces(&self, collection_id: Option<&str>, limit: usize) -> Result<Vec<TraceSummary>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT t.id, t.collection_id, t.kind, t.origin, t.query, t.abstained, t.confidence, t.coverage, t.top_score,
                 t.timings, (SELECT verdict FROM feedback f WHERE f.trace_id = t.id ORDER BY created_at DESC LIMIT 1), t.created_at, t.status
                 FROM traces t WHERE (?1 IS NULL OR t.collection_id = ?1) ORDER BY t.created_at DESC LIMIT ?2",
            )
            .map_err(db)?;
        let rows = stmt
            .query_map(params![collection_id, limit as i64], |r| {
                let timings: lumen_core::events::StageTimings = parse(&r.get::<_, String>(9)?);
                Ok(TraceSummary {
                    id: r.get(0)?,
                    collection_id: r.get(1)?,
                    kind: r.get(2)?,
                    origin: r.get(3)?,
                    query: r.get(4)?,
                    abstained: r.get(5)?,
                    status: status(r.get(12)?),
                    confidence: r.get(6)?,
                    coverage: r.get(7)?,
                    top_score: r.get(8)?,
                    total_ms: timings.total_ms,
                    feedback: r.get(10)?,
                    created_at: r.get(11)?,
                })
            })
            .map_err(db)?;
        collect(rows)
    }

    pub fn weak_traces(
        &self,
        collection_id: &str,
        confidence_below: f32,
    ) -> Result<Vec<(String, String, bool)>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT id, query, abstained FROM traces WHERE collection_id = ?1 AND kind = 'answer'
                 AND (abstained = 1 OR confidence < ?2 OR id IN (SELECT trace_id FROM feedback WHERE verdict != 'helpful'))
                 ORDER BY created_at DESC LIMIT 2000",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![collection_id, confidence_below], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .map_err(db)?,
        )
    }

    pub fn insert_feedback(
        &self,
        trace_id: &str,
        verdict: &str,
        note: Option<&str>,
    ) -> Result<Feedback> {
        let fb = Feedback {
            id: new_id(),
            trace_id: trace_id.into(),
            verdict: verdict.into(),
            note: note.map(String::from),
            created_at: now_ms(),
        };
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        tx.execute(
            "INSERT INTO feedback (id, trace_id, verdict, note, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![fb.id, fb.trace_id, fb.verdict, fb.note, fb.created_at],
        )
        .map_err(db)?;
        nominate(&tx, &fb.trace_id, fb.created_at)?;
        tx.commit().map_err(db)?;
        Ok(fb)
    }

    pub fn feedback(&self, trace_id: &str) -> Result<Vec<Feedback>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT id, trace_id, verdict, note, created_at FROM feedback WHERE trace_id = ?1 ORDER BY created_at")
            .map_err(db)?;
        collect(
            stmt.query_map([trace_id], |r| {
                Ok(Feedback {
                    id: r.get(0)?,
                    trace_id: r.get(1)?,
                    verdict: r.get(2)?,
                    note: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn put_projection(&self, p: &Projection) -> Result<()> {
        let pks: Vec<u8> = p.chunk_pks.iter().flat_map(|x| x.to_le_bytes()).collect();
        let pos: Vec<u8> = p.positions.iter().flat_map(|x| x.to_le_bytes()).collect();
        let assignment: Vec<u8> = p.assignment.iter().flat_map(|x| x.to_le_bytes()).collect();
        self.write()
            .execute(
                "INSERT OR REPLACE INTO projections (index_id, method, chunk_pks, positions, assignment, bounds, clusters, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![p.index_id, p.method, pks, pos, assignment, to_json(&p.bounds), to_json(&p.clusters), p.created_at],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn projection(&self, index_id: &str, method: Option<&str>) -> Result<Option<Projection>> {
        self.read()
            .query_row(
                "SELECT index_id, method, chunk_pks, positions, assignment, bounds, clusters, created_at FROM projections
                 WHERE index_id = ?1 AND (?2 IS NULL OR method = ?2)
                 ORDER BY CASE method WHEN 'umap' THEN 0 WHEN 'umap-tuned' THEN 1 ELSE 2 END, created_at DESC LIMIT 1",
                params![index_id, method],
                |r| {
                    let pks: Vec<u8> = r.get(2)?;
                    let pos: Vec<u8> = r.get(3)?;
                    let assignment: Vec<u8> = r.get(4)?;
                    Ok(Projection {
                        index_id: r.get(0)?,
                        method: r.get(1)?,
                        chunk_pks: pks.as_chunks::<8>().0.iter().map(|b| u64::from_le_bytes(*b)).collect(),
                        positions: pos.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect(),
                        assignment: assignment.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect(),
                        bounds: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or([0.0; 6]),
                        clusters: parse(&r.get::<_, String>(6)?),
                        created_at: r.get(7)?,
                    })
                },
            )
            .optional()
            .map_err(db)
    }

    pub fn projection_stamp(&self, index_id: &str) -> Result<Option<(String, i64)>> {
        self.read()
            .query_row(
                "SELECT method, created_at FROM projections WHERE index_id = ?1
                 ORDER BY CASE method WHEN 'umap' THEN 0 WHEN 'umap-tuned' THEN 1 ELSE 2 END, created_at DESC LIMIT 1",
                [index_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db)
    }

    pub fn projection_methods(&self, index_id: &str) -> Result<Vec<String>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT method FROM projections WHERE index_id = ?1 ORDER BY method")
            .map_err(db)?;
        collect(stmt.query_map([index_id], |r| r.get(0)).map_err(db)?)
    }

    pub fn create_job(
        &self,
        kind: &str,
        collection_id: Option<&str>,
        key: Option<&str>,
    ) -> Result<(Job, bool)> {
        let id = new_id();
        let now = now_ms();
        let (id, created) = {
            let mut conn = self.write();
            let tx = conn.transaction().map_err(db)?;
            let existing = match key {
                Some(key) => tx
                    .query_row(
                        &format!("{JOB_SQL} WHERE idempotency_key = ?1"),
                        [key],
                        job_row,
                    )
                    .optional()
                    .map_err(db)?,
                None => None,
            };
            let outcome = match existing {
                Some(job) if job.collection_id.as_deref() != collection_id => {
                    return Err(Error::Invalid(
                        "this idempotency key is taken by another ingest".into(),
                    ));
                }
                Some(job) => {
                    let reclaimed = tx
                        .execute(
                            "UPDATE jobs SET status = 'queued', progress = 0, message = NULL, updated_at = ?2,
                             owner_id = ?3, host = ?4, pid = ?5, heartbeat_at = ?2
                             WHERE id = ?1 AND status = 'interrupted'",
                            params![job.id, now, self.owner, self.host, std::process::id()],
                        )
                        .map_err(db)?;
                    (job.id, reclaimed == 1)
                }
                None => {
                    tx.execute(
                        "INSERT INTO jobs (id, kind, collection_id, status, progress, idempotency_key, created_at, updated_at,
                         owner_id, host, pid, heartbeat_at)
                         VALUES (?1, ?2, ?3, 'queued', 0, ?4, ?5, ?5, ?6, ?7, ?8, ?5)",
                        params![id, kind, collection_id, key, now, self.owner, self.host, std::process::id()],
                    )
                    .map_err(db)?;
                    (id, true)
                }
            };
            tx.commit().map_err(db)?;
            outcome
        };
        Ok((
            self.job(&id)?
                .ok_or_else(|| Error::Storage("job vanished".into()))?,
            created,
        ))
    }

    pub fn update_job(
        &self,
        id: &str,
        status: &str,
        progress: f64,
        message: Option<&str>,
    ) -> Result<()> {
        self.write()
            .execute(
                "UPDATE jobs SET status = ?2, progress = ?3, message = ?4, updated_at = ?5, heartbeat_at = ?5
                 WHERE id = ?1 AND (owner_id IS NULL OR owner_id = ?6)",
                params![id, status, progress, message, now_ms(), self.owner],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn job(&self, id: &str) -> Result<Option<Job>> {
        self.read()
            .query_row(&format!("{JOB_SQL} WHERE id = ?1"), [id], job_row)
            .optional()
            .map_err(db)
    }

    pub fn jobs(&self, limit: usize) -> Result<Vec<Job>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!("{JOB_SQL} ORDER BY created_at DESC LIMIT ?1"))
            .map_err(db)?;
        collect(stmt.query_map([limit as i64], job_row).map_err(db)?)
    }

    pub fn eval_set(
        &self,
        collection_id: &str,
        name: &str,
        description: Option<&str>,
    ) -> Result<EvalSet> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Invalid("eval set name is empty".into()));
        }
        self.write()
            .execute(
                "INSERT OR IGNORE INTO eval_sets (id, collection_id, name, description, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![new_id(), collection_id, name, description, now_ms()],
            )
            .map_err(db)?;
        self.eval_sets(Some(collection_id))?
            .into_iter()
            .find(|s| s.name == name)
            .ok_or_else(|| Error::Storage("eval set vanished".into()))
    }

    pub fn eval_sets(&self, collection_id: Option<&str>) -> Result<Vec<EvalSet>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT s.id, s.collection_id, s.name, s.description, s.created_at,
                 (SELECT COUNT(*) FROM eval_cases c WHERE c.eval_set_id = s.id)
                 FROM eval_sets s WHERE (?1 IS NULL OR s.collection_id = ?1) ORDER BY s.created_at",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([collection_id], |r| {
                Ok(EvalSet {
                    id: r.get(0)?,
                    collection_id: r.get(1)?,
                    name: r.get(2)?,
                    description: r.get(3)?,
                    created_at: r.get(4)?,
                    case_count: r.get(5)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn put_eval_cases(&self, cases: &[EvalCase]) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO eval_cases (id, eval_set_id, question, answer, gold_spans, anchors, kind, source,
                     split, stale, review, trace_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                     ON CONFLICT(id) DO UPDATE SET question = excluded.question, answer = excluded.answer,
                     gold_spans = excluded.gold_spans, anchors = excluded.anchors, kind = excluded.kind, source = excluded.source,
                     split = excluded.split, stale = excluded.stale, review = excluded.review, trace_id = excluded.trace_id,
                     created_at = excluded.created_at WHERE eval_cases.eval_set_id = excluded.eval_set_id",
                )
                .map_err(db)?;
            for c in cases {
                let written = stmt
                    .execute(params![
                        c.id,
                        c.eval_set_id,
                        c.question,
                        c.answer,
                        to_json(&c.gold_spans),
                        to_json(&c.anchors),
                        c.kind,
                        c.source,
                        c.split,
                        c.stale,
                        c.review,
                        c.trace_id,
                        c.created_at
                    ])
                    .map_err(db)?;
                if written == 0 {
                    return Err(Error::Invalid(format!(
                        "eval case id {} is taken by another eval set",
                        c.id
                    )));
                }
            }
        }
        tx.commit().map_err(db)
    }

    pub fn eval_cases(&self, eval_set_id: &str) -> Result<Vec<EvalCase>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{CASE_SQL} WHERE eval_set_id = ?1 ORDER BY created_at, id"
            ))
            .map_err(db)?;
        collect(stmt.query_map([eval_set_id], case_row).map_err(db)?)
    }

    pub fn eval_case(&self, id: &str) -> Result<Option<EvalCase>> {
        self.read()
            .query_row(&format!("{CASE_SQL} WHERE id = ?1"), [id], case_row)
            .optional()
            .map_err(db)
    }

    pub fn create_experiment(&self, e: &Experiment) -> Result<()> {
        self.write()
            .execute(
                "INSERT OR REPLACE INTO experiments (id, name, collection_id, eval_set_id, stage, data_source, notes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![e.id, e.name, e.collection_id, e.eval_set_id, e.stage, e.data_source, e.notes, e.created_at],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn experiments(&self) -> Result<Vec<Experiment>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT id, name, collection_id, eval_set_id, stage, data_source, notes, created_at FROM experiments ORDER BY created_at DESC")
            .map_err(db)?;
        collect(
            stmt.query_map([], |r| {
                Ok(Experiment {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    collection_id: r.get(2)?,
                    eval_set_id: r.get(3)?,
                    stage: r.get(4)?,
                    data_source: r.get(5)?,
                    notes: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn put_run_result(&self, r: &RunResult) -> Result<()> {
        let written = self.write()
            .execute(
                "INSERT INTO run_results (id, experiment_id, config_name, config, metrics, intervals, latency_p50_ms,
                 latency_p95_ms, cost, per_case, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(id) DO UPDATE SET config_name = excluded.config_name, config = excluded.config,
                 metrics = excluded.metrics, intervals = excluded.intervals, latency_p50_ms = excluded.latency_p50_ms,
                 latency_p95_ms = excluded.latency_p95_ms, cost = excluded.cost, per_case = excluded.per_case,
                 created_at = excluded.created_at WHERE run_results.experiment_id = excluded.experiment_id",
                params![
                    r.id,
                    r.experiment_id,
                    r.config_name,
                    to_json(&r.config),
                    to_json(&r.metrics),
                    to_json(&r.intervals),
                    r.latency_p50_ms,
                    r.latency_p95_ms,
                    r.cost,
                    r.per_case.as_ref().map(to_json),
                    r.created_at
                ],
            )
            .map_err(db)?;
        match written {
            0 => Err(Error::Invalid(format!(
                "run result id {} is taken by another experiment",
                r.id
            ))),
            _ => Ok(()),
        }
    }

    pub fn run_results(&self, experiment_id: &str) -> Result<Vec<RunResult>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT id, experiment_id, config_name, config, metrics, intervals, latency_p50_ms, latency_p95_ms, cost, per_case,
                 created_at FROM run_results WHERE experiment_id = ?1 ORDER BY config_name",
            )
            .map_err(db)?;
        collect(stmt.query_map([experiment_id], run_row).map_err(db)?)
    }

    pub fn insert_api_key(
        &self,
        name: &str,
        prefix: &str,
        hash: &str,
        groups: &[String],
        role: Option<Role>,
    ) -> Result<ApiKey> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Invalid("key name is empty".into()));
        }
        let id = new_id();
        let created_at = now_ms();
        let groups = normalize_groups(groups)?;
        let role = role.unwrap_or_else(|| Role::default_for(&groups));
        self.write()
            .execute(
                "INSERT INTO api_keys (id, name, prefix, hash, created_at, groups, role) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, name, prefix, hash, created_at, to_json(&groups), role.as_str()],
            )
            .map_err(db)?;
        Ok(ApiKey {
            id,
            name: name.into(),
            prefix: prefix.into(),
            revoked: false,
            last_used_at: None,
            created_at,
            groups,
            role,
        })
    }

    pub fn api_key_by_hash(&self, hash: &str) -> Result<Option<ApiKey>> {
        self.read()
            .query_row(
                &format!("{KEY_SQL} WHERE hash = ?1 AND revoked = 0"),
                [hash],
                key_row,
            )
            .optional()
            .map_err(db)
    }

    pub fn api_keys(&self) -> Result<Vec<ApiKey>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!("{KEY_SQL} ORDER BY created_at DESC"))
            .map_err(db)?;
        collect(stmt.query_map([], key_row).map_err(db)?)
    }

    fn key_by_ref(&self, id_or_prefix: &str) -> Result<ApiKey> {
        let mut matches: Vec<ApiKey> = self
            .api_keys()?
            .into_iter()
            .filter(|k| k.id == id_or_prefix || k.prefix == id_or_prefix)
            .collect();
        match matches.len() {
            0 => Err(Error::NotFound(format!("key {id_or_prefix}"))),
            1 => Ok(matches.remove(0)),
            _ => Err(Error::Invalid(format!(
                "`{id_or_prefix}` matches more than one key; pass the id"
            ))),
        }
    }

    pub fn set_key_role(&self, id_or_prefix: &str, role: Role) -> Result<ApiKey> {
        let mut key = self.key_by_ref(id_or_prefix)?;
        self.write()
            .execute(
                "UPDATE api_keys SET role = ?2 WHERE id = ?1",
                params![key.id, role.as_str()],
            )
            .map_err(db)?;
        key.role = role;
        Ok(key)
    }

    pub fn set_key_groups(&self, id_or_prefix: &str, groups: &[String]) -> Result<ApiKey> {
        let groups = normalize_groups(groups)?;
        let mut key = self.key_by_ref(id_or_prefix)?;
        self.write()
            .execute(
                "UPDATE api_keys SET groups = ?2 WHERE id = ?1",
                params![key.id, to_json(&groups)],
            )
            .map_err(db)?;
        key.groups = groups;
        Ok(key)
    }

    pub fn set_read_groups(&self, collection_id: &str, groups: &[String]) -> Result<()> {
        let groups = normalize_groups(groups)?;
        self.write()
            .execute(
                "UPDATE collections SET read_groups = ?2 WHERE id = ?1",
                params![collection_id, to_json(&groups)],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn active_key_count(&self) -> Result<i64> {
        self.read()
            .query_row("SELECT COUNT(*) FROM api_keys WHERE revoked = 0", [], |r| {
                r.get(0)
            })
            .map_err(db)
    }

    pub fn revoke_api_key(&self, id: &str) -> Result<bool> {
        Ok(self
            .write()
            .execute("UPDATE api_keys SET revoked = 1 WHERE id = ?1", [id])
            .map_err(db)?
            > 0)
    }

    pub fn backup_into(&self, dest: &Path) -> Result<()> {
        let dest = dest
            .to_str()
            .ok_or_else(|| Error::Invalid(format!("{} is not valid UTF-8", dest.display())))?;
        self.read().execute("VACUUM INTO ?1", [dest]).map_err(db)?;
        Ok(())
    }

    pub fn ensure_undamaged(&self) -> Result<()> {
        let found: String = self
            .read()
            .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .map_err(db)?;
        if found != "ok" {
            return Err(Error::Storage(format!("the database is damaged: {found}")));
        }
        Ok(())
    }

    pub fn record_audit(&self, actor: &str, method: &str, path: &str, status: u16) -> Result<()> {
        self.write()
            .execute(
                "INSERT INTO audit_events (at, actor, method, path, status) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![now_ms(), actor, method, path, status],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn audit_events(&self, limit: usize, before: Option<i64>) -> Result<Vec<AuditEvent>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT id, at, actor, method, path, status FROM audit_events                  WHERE id < ?1 ORDER BY id DESC LIMIT ?2",
            )
            .map_err(db)?;
        let rows = stmt
            .query_map(
                params![before.unwrap_or(i64::MAX), limit.min(1000) as i64],
                |r| {
                    Ok(AuditEvent {
                        id: r.get(0)?,
                        at: r.get(1)?,
                        actor: r.get(2)?,
                        method: r.get(3)?,
                        path: r.get(4)?,
                        status: r.get(5)?,
                    })
                },
            )
            .map_err(db)?;
        collect(rows)
    }

    pub fn touch_api_key(&self, id: &str) -> Result<()> {
        self.write()
            .execute(
                "UPDATE api_keys SET last_used_at = ?2 WHERE id = ?1",
                params![id, now_ms()],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn save_prompt(&self, name: &str, body: &str) -> Result<Prompt> {
        let hash = content_hash(body);
        if let Some(latest) = self.prompt(name)?
            && latest.content_hash == hash
        {
            return Ok(latest);
        }
        self.write()
            .execute(
                "INSERT INTO prompts (name, version, body, content_hash, created_at)
                 SELECT ?1, COALESCE(MAX(version), 0) + 1, ?2, ?3, ?4 FROM prompts WHERE name = ?1
                 HAVING NOT EXISTS (SELECT 1 FROM prompts p WHERE p.name = ?1 AND p.content_hash = ?3
                     AND p.version = (SELECT MAX(version) FROM prompts WHERE name = ?1))",
                params![name, body, hash, now_ms()],
            )
            .map_err(db)?;
        self.prompt(name)?
            .ok_or_else(|| Error::Storage("prompt vanished".into()))
    }

    pub fn prompt(&self, name: &str) -> Result<Option<Prompt>> {
        self.read()
            .query_row(
                "SELECT name, version, body, content_hash, created_at FROM prompts WHERE name = ?1 ORDER BY version DESC LIMIT 1",
                [name],
                |r| Ok(Prompt { name: r.get(0)?, version: r.get(1)?, body: r.get(2)?, content_hash: r.get(3)?, created_at: r.get(4)? }),
            )
            .optional()
            .map_err(db)
    }

    pub fn prompts(&self) -> Result<Vec<Prompt>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT name, version, body, content_hash, created_at FROM prompts ORDER BY name, version DESC")
            .map_err(db)?;
        collect(
            stmt.query_map([], |r| {
                Ok(Prompt {
                    name: r.get(0)?,
                    version: r.get(1)?,
                    body: r.get(2)?,
                    content_hash: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })
            .map_err(db)?,
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use lumen_core::temporal::parse_time;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, s)
    }

    fn src(uri: &str, text: &str) -> SourceDoc {
        SourceDoc {
            uri: uri.into(),
            title: uri.into(),
            kind: DocKind::Markdown,
            language: None,
            text: text.into(),
        }
    }

    #[test]
    fn an_id_taken_elsewhere_is_never_overwritten() {
        let (_d, s) = store();
        let a = s.create_collection("a", LlmPolicy::LocalOnly).unwrap();
        let b = s.create_collection("b", LlmPolicy::LocalOnly).unwrap();
        let mine = s.eval_set(&a.id, "set", None).unwrap();
        let theirs = s.eval_set(&b.id, "set", None).unwrap();
        let case = |set: &str, question: &str| EvalCase {
            id: "case".into(),
            eval_set_id: set.into(),
            question: question.into(),
            answer: None,
            gold_spans: vec![],
            anchors: vec![],
            kind: "factual".into(),
            source: "synthetic".into(),
            split: "test".into(),
            stale: false,
            review: "pending".into(),
            trace_id: None,
            created_at: 0,
        };
        s.put_eval_cases(&[case(&mine.id, "first")]).unwrap();
        s.put_eval_cases(&[case(&mine.id, "second")]).unwrap();
        let refused = s.put_eval_cases(&[case(&theirs.id, "stolen")]).unwrap_err();
        assert!(
            refused.to_string().contains("another eval set"),
            "{refused}"
        );
        let kept = s.eval_case("case").unwrap().unwrap();
        assert_eq!(
            (kept.eval_set_id, kept.question),
            (mine.id, "second".into())
        );

        let experiment = |id: &str| Experiment {
            id: id.into(),
            name: id.into(),
            collection_id: None,
            eval_set_id: None,
            stage: String::new(),
            data_source: String::new(),
            notes: None,
            created_at: 0,
        };
        let result = |experiment: &str, name: &str| RunResult {
            id: "run".into(),
            experiment_id: experiment.into(),
            config_name: name.into(),
            config: serde_json::json!({}),
            metrics: serde_json::json!({}),
            intervals: serde_json::json!({}),
            latency_p50_ms: None,
            latency_p95_ms: None,
            cost: None,
            per_case: None,
            created_at: 0,
        };
        s.create_experiment(&experiment("one")).unwrap();
        s.create_experiment(&experiment("two")).unwrap();
        s.put_run_result(&result("one", "first")).unwrap();
        s.put_run_result(&result("one", "second")).unwrap();
        assert!(s.put_run_result(&result("two", "stolen")).is_err());
        assert_eq!(s.run_results("one").unwrap()[0].config_name, "second");
        assert!(s.run_results("two").unwrap().is_empty());
    }

    #[test]
    fn documents_are_skipped_by_hash() {
        let (_d, s) = store();
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        assert_eq!(
            s.create_collection("docs", LlmPolicy::RemoteAllowed)
                .unwrap()
                .id,
            c.id
        );
        let (doc, change) = s.upsert_document(&c.id, &src("a.md", "hello")).unwrap();
        assert_eq!(change, DocumentChange::Inserted);
        assert_eq!(
            s.upsert_document(&c.id, &src("a.md", "hello")).unwrap().1,
            DocumentChange::Unchanged
        );
        let (again, change) = s
            .upsert_document(&c.id, &src("a.md", "hello again"))
            .unwrap();
        assert_eq!(change, DocumentChange::Updated);
        assert_eq!(again.id, doc.id);
        assert_eq!(s.collection("docs").unwrap().unwrap().document_count, 1);
    }

    #[test]
    fn chunks_replace_per_document() {
        let (_d, s) = store();
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        let (doc, _) = s
            .upsert_document(&c.id, &src("a.md", "one two three"))
            .unwrap();
        let (index, created) = s
            .find_or_create_index(
                &c.id,
                "fixed-64-0",
                "hash-384",
                "flat",
                384,
                &serde_json::json!({}),
            )
            .unwrap();
        assert!(created);
        let drafts = vec![ChunkDraft {
            start: 0,
            end: 3,
            heading_path: vec!["H".into()],
            text: "one".into(),
        }];
        let (removed, first) = s.replace_chunks(&index.id, &doc.id, &drafts).unwrap();
        assert!(removed.is_empty());
        let (removed, _) = s.replace_chunks(&index.id, &doc.id, &drafts).unwrap();
        assert_eq!(removed, vec![first[0].0]);
        assert_eq!(s.index(&index.id).unwrap().unwrap().chunk_count, 1);
        let got = s.chunks_for_document(&index.id, &doc.id).unwrap();
        assert_eq!(got[0].heading_path, ["H"]);
        let (_, three) = s
            .replace_chunks(
                &index.id,
                &doc.id,
                &[drafts.clone(), drafts.clone(), drafts].concat(),
            )
            .unwrap();
        let page = s.chunks_after(&index.id, 0, 2).unwrap();
        assert_eq!(page.len(), 2);
        let rest = s.chunks_after(&index.id, page[1].0, 2).unwrap();
        assert_eq!(
            rest.iter().map(|(pk, _)| *pk).collect::<Vec<_>>(),
            [three[2].0]
        );
    }

    #[test]
    fn only_a_non_default_index_can_be_removed() {
        let (_d, s) = store();
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        let (doc, _) = s
            .upsert_document(&c.id, &src("a.md", "one two three"))
            .unwrap();
        let index = |chunker: &str| {
            s.find_or_create_index(
                &c.id,
                chunker,
                "hash-384",
                "flat",
                384,
                &serde_json::json!({}),
            )
            .unwrap()
            .0
        };
        let (kept, stray) = (index("fixed-64-0"), index("fixed-128-0"));
        s.set_default_index(&c.id, &kept.id).unwrap();
        let drafts = vec![ChunkDraft {
            start: 0,
            end: 3,
            heading_path: vec![],
            text: "one".into(),
        }];
        s.replace_chunks(&stray.id, &doc.id, &drafts).unwrap();
        assert!(matches!(
            s.remove_index(&kept.id),
            Err(Error::Invalid(m)) if m.contains("'docs'")
        ));
        assert!(matches!(s.remove_index("missing"), Err(Error::NotFound(_))));
        assert_eq!(s.remove_index(&stray.id).unwrap().chunk_count, 1);
        assert!(s.index(&stray.id).unwrap().is_none());
        assert!(
            s.chunks_for_document(&stray.id, &doc.id)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            s.indexes(&c.id)
                .unwrap()
                .iter()
                .map(|i| &i.id)
                .collect::<Vec<_>>(),
            [&kept.id]
        );
    }

    #[test]
    fn idempotent_jobs_and_prompt_versions() {
        let (_d, s) = store();
        let (a, created) = s.create_job("ingest", None, Some("k1")).unwrap();
        assert!(created);
        let (b, created) = s.create_job("ingest", None, Some("k1")).unwrap();
        assert!(!created);
        assert_eq!(a.id, b.id);
        assert_eq!(s.save_prompt("answer", "v1").unwrap().version, 1);
        assert_eq!(s.save_prompt("answer", "v1").unwrap().version, 1);
        assert_eq!(s.save_prompt("answer", "v2").unwrap().version, 2);
    }

    fn running_work(s: &Store) -> (String, Job) {
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        let (job, _) = s.create_job("ingest", Some(&c.id), Some("k")).unwrap();
        s.update_job(&job.id, "running", 0.5, None).unwrap();
        let config = serde_json::json!({});
        s.find_or_create_index(&c.id, "chunker", "embedder", "flat", 4, &config)
            .unwrap();
        (c.id, job)
    }

    fn states(s: &Store, collection: &str, job: &str) -> (String, IndexStatus) {
        (
            s.job(job).unwrap().unwrap().status,
            s.indexes(collection).unwrap()[0].status,
        )
    }

    #[test]
    fn work_whose_owner_died_is_marked_interrupted_after_the_lease() {
        let (dir, owner) = store();
        let (c, job) = running_work(&owner);
        drop(owner);
        let other = Store::open(&dir.path().join("lumen.db")).unwrap();
        assert_eq!(other.expire_leases(now_ms()).unwrap(), 0);
        assert_eq!(other.expire_leases(now_ms() + LEASE_MS + 1).unwrap(), 2);
        assert_eq!(
            states(&other, &c, &job.id),
            ("interrupted".into(), IndexStatus::Interrupted)
        );
        let message = other.job(&job.id).unwrap().unwrap().message.unwrap();
        assert!(message.contains("stopped renewing"), "{message}");
    }

    #[test]
    fn a_live_owner_is_never_stolen_from() {
        let (dir, owner) = store();
        let (c, job) = running_work(&owner);
        let other = Store::open(&dir.path().join("lumen.db")).unwrap();
        let later = now_ms() + LEASE_MS * 10;
        owner.renew_leases(later).unwrap();
        assert_eq!(other.expire_leases(later + LEASE_MS - 1).unwrap(), 0);
        assert_eq!(
            states(&other, &c, &job.id),
            ("running".into(), IndexStatus::Building)
        );
    }

    #[test]
    fn a_dead_owner_is_still_expired_after_the_clock_is_set_back() {
        let (dir, owner) = store();
        let (c, job) = running_work(&owner);
        drop(owner);
        let other = Store::open(&dir.path().join("lumen.db")).unwrap();
        let back = now_ms() - LEASE_MS * 1000;
        assert_eq!(other.expire_leases(back).unwrap(), 0);
        assert_eq!(other.expire_leases(back + LEASE_MS + 1).unwrap(), 2);
        assert_eq!(
            states(&other, &c, &job.id),
            ("interrupted".into(), IndexStatus::Interrupted)
        );
        let (again, claimed) = other.create_job("ingest", Some(&c), Some("k")).unwrap();
        assert!(claimed);
        assert_eq!(again.id, job.id);
    }

    #[test]
    fn a_live_owner_is_not_stolen_from_when_the_clock_is_set_back() {
        let (dir, owner) = store();
        let (c, job) = running_work(&owner);
        let other = Store::open(&dir.path().join("lumen.db")).unwrap();
        let back = now_ms() - LEASE_MS * 1000;
        assert_eq!(other.expire_leases(back).unwrap(), 0);
        owner.renew_leases(back + LEASE_MS - 1).unwrap();
        assert_eq!(other.expire_leases(back + LEASE_MS + 1).unwrap(), 0);
        assert_eq!(
            states(&other, &c, &job.id),
            ("running".into(), IndexStatus::Building)
        );
    }

    #[test]
    fn a_live_owner_is_not_stolen_from_after_the_clock_jumps_forward() {
        let (dir, owner) = store();
        let (c, job) = running_work(&owner);
        let other = Store::open(&dir.path().join("lumen.db")).unwrap();
        assert_eq!(other.expire_leases(now_ms() + LEASE_MS * 1000).unwrap(), 0);
        assert_eq!(
            states(&other, &c, &job.id),
            ("running".into(), IndexStatus::Building)
        );
        drop(owner);
        assert_eq!(other.expire_leases(now_ms() + LEASE_MS * 2000).unwrap(), 2);
    }

    #[test]
    fn leases_expire_all_at_once_or_not_at_all() {
        let (dir, owner) = store();
        let (c, job) = running_work(&owner);
        drop(owner);
        let other = Store::open(&dir.path().join("lumen.db")).unwrap();
        other
            .write()
            .execute_batch(
                "CREATE TRIGGER refuse BEFORE UPDATE OF status ON indexes
                 BEGIN SELECT RAISE(ABORT, 'refused'); END;",
            )
            .unwrap();
        assert!(other.expire_leases(now_ms() + LEASE_MS + 1).is_err());
        assert_eq!(
            states(&other, &c, &job.id),
            ("running".into(), IndexStatus::Building)
        );
    }

    #[test]
    fn the_heartbeat_thread_renews_what_this_process_owns() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lumen.db");
        let owner = Arc::new(Store::open(&path).unwrap());
        let (c, job) = running_work(&owner);
        let conn = Connection::open(&path).unwrap();
        conn.execute("UPDATE jobs SET heartbeat_at = 0", [])
            .unwrap();
        Store::keep_leases(&owner, Duration::from_millis(5));
        let beat = || {
            conn.query_row("SELECT heartbeat_at FROM jobs", [], |r| r.get::<_, i64>(0))
                .unwrap()
        };
        for _ in 0..1000 {
            if beat() > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(beat() > 0);
        assert_eq!(
            states(&owner, &c, &job.id),
            ("running".into(), IndexStatus::Building)
        );
    }

    #[test]
    fn two_processes_racing_for_a_dead_lease_leave_one_winner() {
        let (dir, owner) = store();
        let (c, job) = running_work(&owner);
        drop(owner);
        let path = dir.path().join("lumen.db");
        let rivals = [Store::open(&path).unwrap(), Store::open(&path).unwrap()];
        let start = std::sync::Barrier::new(2);
        let later = now_ms() + LEASE_MS + 1;
        let claimed: Vec<usize> = std::thread::scope(|scope| {
            let running: Vec<_> = rivals
                .iter()
                .map(|s| {
                    scope.spawn(|| {
                        start.wait();
                        s.expire_leases(later).unwrap()
                    })
                })
                .collect();
            running.into_iter().map(|t| t.join().unwrap()).collect()
        });
        assert_eq!(claimed.iter().sum::<usize>(), 2, "{claimed:?}");
        assert_eq!(
            states(&rivals[0], &c, &job.id),
            ("interrupted".into(), IndexStatus::Interrupted)
        );
    }

    #[test]
    fn rows_from_before_leases_count_as_expired() {
        let (dir, owner) = store();
        let (c, job) = running_work(&owner);
        drop(owner);
        let path = dir.path().join("lumen.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("DROP TABLE check_runs; DROP TABLE repo_tasks; DROP TABLE agent_tasks; DROP TABLE project_folders; DROP TABLE scheduled_tasks; ALTER TABLE messages DROP COLUMN imported; DROP VIEW learning_signals; DROP TRIGGER removed_documents_keep_no_signal; DROP TRIGGER deleted_documents_keep_no_signal; DROP TRIGGER deleted_conversations_keep_no_signal; DROP TRIGGER deleted_results_keep_no_signal; DROP TRIGGER deleted_projects_keep_no_signal; DROP TABLE learning_promotions; DROP INDEX exposures_by_document; DROP TABLE repository_commands; DROP TABLE repositories; DROP TABLE spending_limits; DROP TABLE model_usage; DROP TABLE skill_approvals; DROP TABLE tool_approvals; DROP TABLE project_tool_servers; DROP TABLE tool_servers; DROP TABLE actions; DROP TRIGGER removed_documents_support_no_fact; DROP TABLE fact_sources; DROP TABLE fact_events; DROP TABLE facts; DROP TRIGGER removed_documents_need_checks; DROP TABLE claim_evidence; DROP TABLE verdict_state; DROP TABLE verdict_events; DROP TABLE spans; DROP TABLE sync_runs; DROP TRIGGER new_documents_join_their_source; DROP TABLE source_items; DROP TABLE sources; DROP INDEX documents_removed; ALTER TABLE documents DROP COLUMN removed_at; DROP TABLE outputs; DROP TABLE output_versions; DROP TABLE connections; DROP TABLE message_traces; DROP TABLE messages; DROP TABLE conversations; DROP TABLE search_words; DROP TABLE search_entries; DROP TABLE project_collections; DROP TABLE projects; DROP TABLE workspaces; ALTER TABLE collections DROP COLUMN workspace_id; ALTER TABLE collections DROP COLUMN display_name; ALTER TABLE jobs DROP COLUMN owner_id; ALTER TABLE jobs DROP COLUMN host; ALTER TABLE jobs DROP COLUMN pid; ALTER TABLE jobs DROP COLUMN heartbeat_at; ALTER TABLE indexes DROP COLUMN owner_id; ALTER TABLE indexes DROP COLUMN host; ALTER TABLE indexes DROP COLUMN pid; ALTER TABLE indexes DROP COLUMN heartbeat_at; DROP TABLE share_ledger; DROP TABLE share_consents; DROP TABLE review_items; DROP TABLE app_settings; DROP TABLE judgements; DROP TABLE labellers; DROP TABLE signals; DROP TABLE artefacts; DROP TABLE champions; DROP TABLE learn_events; DROP TABLE regression_cases; DROP TABLE holdouts; DROP TABLE claims; ALTER TABLE traces DROP COLUMN repairs; ALTER TABLE traces DROP COLUMN completeness_note; PRAGMA user_version = 9;")
            .unwrap();
        drop(conn);
        let upgraded = Store::open(&path).unwrap();
        assert_eq!(
            states(&upgraded, &c, &job.id),
            ("interrupted".into(), IndexStatus::Interrupted)
        );
    }

    #[test]
    fn a_retry_takes_over_an_interrupted_job_and_shuts_out_its_old_owner() {
        let (dir, owner) = store();
        let (c, job) = running_work(&owner);
        owner.abandon_job(&job.id).unwrap();
        let other = Store::open(&dir.path().join("lumen.db")).unwrap();
        let (retried, again) = other.create_job("ingest", Some(&c), Some("k")).unwrap();
        assert!(again);
        assert_eq!(retried.id, job.id);
        assert_eq!(retried.status, "queued");
        owner.update_job(&job.id, "failed", 0.0, None).unwrap();
        assert_eq!(other.job(&job.id).unwrap().unwrap().status, "queued");
        let hr = other.create_collection("hr", LlmPolicy::LocalOnly).unwrap();
        let err = other
            .create_job("ingest", Some(&hr.id), Some("k"))
            .unwrap_err();
        assert!(err.to_string().contains("taken"), "{err}");
    }

    #[test]
    fn validity_comes_from_front_matter_and_dated_lists_only_what_matters() {
        let (_d, s) = store();
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        s.upsert_document(&c.id, &src("plain.md", "no dates"))
            .unwrap();
        let (doc, _) = s
            .upsert_document(
                &c.id,
                &src(
                    "v2.md",
                    "---
valid_from: 2024-01-01
supersedes: v1.md
---
new",
                ),
            )
            .unwrap();
        assert_eq!(doc.validity.supersedes.as_deref(), Some("v1.md"));
        assert_eq!(s.document(&doc.id).unwrap().unwrap().validity, doc.validity);
        let dated = s.dated(&c.id, None).unwrap();
        assert_eq!(dated.len(), 1);
        assert_eq!(dated[0].uri, "v2.md");
        assert_eq!(s.dated(&c.id, Some(0)).unwrap().len(), 2);
    }

    #[test]
    fn ingest_flags_override_front_matter_and_reach_unchanged_documents() {
        let (_d, s) = store();
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        let doc = src(
            "v2.md",
            "---\nvalid_from: 2024-01-01\nsupersedes: v1.md\n---\nnew",
        );
        let flags = Validity {
            valid_until: parse_time("2025-01-01"),
            ..Validity::default()
        };
        let (first, _) = s.upsert_dated(&c.id, &doc, &flags).unwrap();
        assert_eq!(first.validity.valid_from, parse_time("2024-01-01"));
        assert_eq!(first.validity.valid_until, parse_time("2025-01-01"));
        assert_eq!(first.validity.supersedes.as_deref(), Some("v1.md"));
        let flags = Validity {
            valid_from: parse_time("2023-06-01"),
            ..Validity::default()
        };
        let (again, change) = s.upsert_dated(&c.id, &doc, &flags).unwrap();
        assert_eq!(change, DocumentChange::Unchanged);
        assert_eq!(again.validity.valid_from, parse_time("2023-06-01"));
        assert_eq!(again.validity.valid_until, None);
    }

    #[test]
    fn embedding_cache_round_trips() {
        let (_d, s) = store();
        s.cache_vectors("e", &[("h".into(), vec![0.5, -1.0])])
            .unwrap();
        let got = s
            .cached_vectors("e", &["h".into(), "missing".into()])
            .unwrap();
        assert_eq!(got["h"], vec![0.5, -1.0]);
        assert_eq!(got.len(), 1);
    }

    #[test]
    fn a_changed_file_keeps_the_day_it_was_first_added() {
        let (_d, s) = store();
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        let (doc, _) = s.upsert_document(&c.id, &src("a.md", "first")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let (changed, _) = s.upsert_document(&c.id, &src("a.md", "second")).unwrap();
        assert!(changed.updated_at > doc.updated_at);
        assert_eq!(s.first_added(&doc.id).unwrap(), Some(doc.updated_at));
        assert_eq!(s.first_added("unknown").unwrap(), None);
    }

    #[test]
    fn revisions_keep_superseded_text_and_flag_outdated_indexes() {
        let (_d, s) = store();
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        let (doc, _) = s.upsert_document(&c.id, &src("a.md", "first")).unwrap();
        assert_eq!(doc.revision, 1);
        let (index, _) = s
            .find_or_create_index(
                &c.id,
                "fixed",
                "hash-384",
                "flat",
                384,
                &serde_json::json!({}),
            )
            .unwrap();
        let drafts = vec![ChunkDraft {
            start: 0,
            end: 5,
            heading_path: vec![],
            text: "first".into(),
        }];
        s.replace_chunks(&index.id, &doc.id, &drafts).unwrap();
        assert!(!s.indexes(&c.id).unwrap()[0].outdated);
        let (doc, _) = s.upsert_document(&c.id, &src("a.md", "second")).unwrap();
        assert_eq!(doc.revision, 2);
        assert_eq!(
            s.document_text_at(&doc.id, 1).unwrap().as_deref(),
            Some("first")
        );
        assert_eq!(
            s.document_text_at(&doc.id, 2).unwrap().as_deref(),
            Some("second")
        );
        assert!(s.indexes(&c.id).unwrap()[0].outdated);
        assert!(s.current_chunks(&index.id, &doc.id).unwrap().is_empty());
        let (_, chunks) = s.replace_chunks(&index.id, &doc.id, &drafts).unwrap();
        assert_eq!(chunks[0].1.revision, 2);
        assert!(!s.indexes(&c.id).unwrap()[0].outdated);
        assert_eq!(s.document_revisions(&doc.id).unwrap().len(), 2);
    }

    #[test]
    fn replaced_chunks_are_archived_and_replayed_at_their_time() {
        let (_d, s) = store();
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        let (index, _) = s
            .find_or_create_index(
                &c.id,
                "fixed",
                "hash-384",
                "flat",
                384,
                &serde_json::json!({}),
            )
            .unwrap();
        let draft = |text: &str| ChunkDraft {
            start: 0,
            end: text.len(),
            heading_path: vec![],
            text: text.into(),
        };
        let (doc, _) = s.upsert_document(&c.id, &src("a.md", "old rule")).unwrap();
        s.replace_chunks(&index.id, &doc.id, &[draft("old rule")])
            .unwrap();
        s.replace_chunks(&index.id, &doc.id, &[draft("old rule")])
            .unwrap();
        s.upsert_document(&c.id, &src("a.md", "new rule")).unwrap();
        let (_, second) = s
            .replace_chunks(&index.id, &doc.id, &[draft("new rule")])
            .unwrap();
        s.write()
            .execute(
                "UPDATE document_revisions SET created_at = revision * 1000 WHERE document_id = ?1",
                [&doc.id],
            )
            .unwrap();
        assert!(s.replay(&index.id, &c.id, 500).unwrap().chunks.is_empty());
        let past = s.replay(&index.id, &c.id, 1500).unwrap();
        assert_eq!(past.chunks.len(), 1);
        assert_eq!(past.chunks[0].1.text, "old rule");
        assert_eq!(past.chunks[0].1.revision, 1);
        assert_eq!(past.hidden, HashSet::from([second[0].0]));
        assert!(s.replay(&index.id, &c.id, 2500).unwrap().chunks.is_empty());
        s.upsert_document(&c.id, &src("a.md", "third rule"))
            .unwrap();
        s.write()
            .execute(
                "UPDATE document_revisions SET created_at = revision * 1000 WHERE document_id = ?1",
                [&doc.id],
            )
            .unwrap();
        assert_eq!(s.prune_revisions(i64::MAX).unwrap(), 2);
        assert!(s.replay(&index.id, &c.id, 1500).unwrap().chunks.is_empty());
    }

    #[test]
    fn prune_keeps_current_and_referenced_revisions() {
        let (_d, s) = store();
        let c = s.create_collection("docs", LlmPolicy::LocalOnly).unwrap();
        let (doc, _) = s.upsert_document(&c.id, &src("a.md", "one")).unwrap();
        s.upsert_document(&c.id, &src("a.md", "two")).unwrap();
        s.upsert_document(&c.id, &src("a.md", "three")).unwrap();
        let set = s.eval_set(&c.id, "gold", None).unwrap();
        s.put_eval_cases(&[EvalCase {
            id: "case".into(),
            eval_set_id: set.id.clone(),
            question: "q".into(),
            answer: None,
            gold_spans: vec![lumen_core::span::Span {
                document_id: doc.id.clone(),
                start: 0,
                end: 3,
                revision: Some(1),
            }],
            anchors: vec![],
            kind: "factual".into(),
            source: "human".into(),
            split: "test".into(),
            stale: false,
            review: "pending".into(),
            trace_id: None,
            created_at: 0,
        }])
        .unwrap();
        assert_eq!(s.prune_revisions(0).unwrap(), 0);
        assert_eq!(s.prune_revisions(i64::MAX).unwrap(), 1);
        let left: Vec<u32> = s
            .document_revisions(&doc.id)
            .unwrap()
            .iter()
            .map(|r| r.revision)
            .collect();
        assert_eq!(left, [1, 3]);
    }

    #[test]
    fn migration_upgrades_a_pre_revision_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lumen.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            conn.execute_batch(
                "INSERT INTO collections (id, name, llm_policy, created_at) VALUES ('c', 'docs', 'local_only', 0);
                 INSERT INTO documents (id, collection_id, uri, title, kind, content_hash, text, char_len, updated_at)
                 VALUES ('d', 'c', 'a.md', 'a', 'markdown', 'h', 'hello', 5, 7);
                 INSERT INTO eval_sets (id, collection_id, name, created_at) VALUES ('e', 'c', 'gold', 0);
                 INSERT INTO eval_cases (id, eval_set_id, question, gold_spans, anchors, kind, source, created_at)
                 VALUES ('k', 'e', 'q', '[{\"document_id\":\"d\",\"start\":0,\"end\":5}]', '[]', 'factual', 'human', 0);",
            )
            .unwrap();
        }
        Store::open(&path).unwrap();
        let s = Store::open(&path).unwrap();
        assert_eq!(s.document("d").unwrap().unwrap().revision, 1);
        assert_eq!(
            s.document_text_at("d", 1).unwrap().as_deref(),
            Some("hello")
        );
        let case = s.eval_case("k").unwrap().unwrap();
        assert_eq!(case.gold_spans[0].revision, Some(1));
    }

    #[test]
    fn existing_keys_keep_full_access_and_groups_are_normalized() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lumen.db");
        let s = Store::open(&path).unwrap();
        let key = s.insert_api_key("old", "lm_old", "h", &[], None).unwrap();
        drop(s);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP TABLE check_runs; DROP TABLE repo_tasks; DROP TABLE agent_tasks; DROP TABLE project_folders; DROP TABLE scheduled_tasks; ALTER TABLE messages DROP COLUMN imported; DROP VIEW learning_signals; DROP TRIGGER removed_documents_keep_no_signal; DROP TRIGGER deleted_documents_keep_no_signal; DROP TRIGGER deleted_conversations_keep_no_signal; DROP TRIGGER deleted_results_keep_no_signal; DROP TRIGGER deleted_projects_keep_no_signal; DROP TABLE learning_promotions; DROP INDEX exposures_by_document; DROP TABLE repository_commands; DROP TABLE repositories; DROP TABLE spending_limits; DROP TABLE model_usage; DROP TABLE skill_approvals; DROP TABLE tool_approvals; DROP TABLE project_tool_servers; DROP TABLE tool_servers; DROP TABLE actions; DROP TRIGGER removed_documents_support_no_fact; DROP TABLE fact_sources; DROP TABLE fact_events; DROP TABLE facts; DROP TRIGGER removed_documents_need_checks; DROP TABLE claim_evidence; DROP TABLE verdict_state; DROP TABLE verdict_events; DROP TABLE spans; DROP TABLE sync_runs; DROP TRIGGER new_documents_join_their_source; DROP TABLE source_items; DROP TABLE sources; DROP INDEX documents_removed; ALTER TABLE documents DROP COLUMN removed_at; DROP TABLE outputs; DROP TABLE output_versions; DROP TABLE connections; DROP TABLE message_traces; DROP TABLE messages; DROP TABLE conversations; DROP TABLE search_words; DROP TABLE search_entries; DROP TABLE project_collections; DROP TABLE projects; DROP TABLE workspaces; ALTER TABLE collections DROP COLUMN workspace_id; ALTER TABLE collections DROP COLUMN display_name; ALTER TABLE jobs DROP COLUMN owner_id; ALTER TABLE jobs DROP COLUMN host; ALTER TABLE jobs DROP COLUMN pid; ALTER TABLE jobs DROP COLUMN heartbeat_at; ALTER TABLE indexes DROP COLUMN owner_id; ALTER TABLE indexes DROP COLUMN host; ALTER TABLE indexes DROP COLUMN pid; ALTER TABLE indexes DROP COLUMN heartbeat_at; ALTER TABLE api_keys DROP COLUMN role; ALTER TABLE api_keys DROP COLUMN groups; ALTER TABLE collections DROP COLUMN read_groups; ALTER TABLE traces DROP COLUMN status; ALTER TABLE traces DROP COLUMN shown_answer; DROP TABLE share_ledger; DROP TABLE share_consents; DROP TABLE review_items; DROP TABLE app_settings; DROP TABLE judgements; DROP TABLE labellers; DROP TABLE signals; DROP TABLE artefacts; DROP TABLE champions; DROP TABLE learn_events; DROP TABLE regression_cases; DROP TABLE holdouts; DROP TABLE claims; ALTER TABLE traces DROP COLUMN repairs; ALTER TABLE traces DROP COLUMN completeness_note; PRAGMA user_version = 5;",
        )
        .unwrap();
        drop(conn);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.api_keys().unwrap()[0].groups, vec!["*".to_string()]);
        assert_eq!(s.api_keys().unwrap()[0].role, Role::Admin);
        let fresh = s.insert_api_key("new", "lm_new", "h2", &[], None).unwrap();
        assert!(fresh.groups.is_empty());
        assert_eq!(fresh.role, Role::Editor);
        let reader = s
            .insert_api_key("ro", "lm_ro", "h3", &["*".into()], Some(Role::Reader))
            .unwrap();
        assert_eq!(reader.role, Role::Reader);
        assert_eq!(
            s.set_key_role(&reader.prefix, Role::Admin).unwrap().role,
            Role::Admin
        );
        assert_eq!(s.api_key_by_hash("h3").unwrap().unwrap().role, Role::Admin);
        assert!("owner".parse::<Role>().is_err());
        let set = s
            .set_key_groups(&key.id, &[" hr , legal".into(), "hr".into()])
            .unwrap();
        assert_eq!(set.groups, vec!["hr".to_string(), "legal".to_string()]);
        assert!(s.set_key_groups(&key.id, &["bad group".into()]).is_err());
        assert!(s.set_key_groups("missing", &[]).is_err());
        let c = s.create_collection("hr", LlmPolicy::LocalOnly).unwrap();
        assert!(c.read_groups.is_empty());
        s.set_read_groups(&c.id, &["hr".into()]).unwrap();
        assert_eq!(
            s.collection("hr").unwrap().unwrap().read_groups,
            vec!["hr".to_string()]
        );
        s.set_read_groups(&c.id, &[String::new()]).unwrap();
        assert!(s.collection("hr").unwrap().unwrap().read_groups.is_empty());
    }

    pub(crate) fn answer_trace(id: &str, abstained: bool) -> TraceRecord {
        TraceRecord {
            id: id.into(),
            collection_id: None,
            index_id: None,
            kind: "answer".into(),
            origin: "api".into(),
            query: "q".into(),
            answer: Some("draft".into()),
            abstained,
            confidence: None,
            coverage: None,
            top_score: None,
            generator: None,
            timings: Default::default(),
            hits: vec![],
            sources: vec![],
            claims: vec![],
            repairs: Vec::new(),
            abstain: None,
            status: None,
            shown_answer: None,
            completeness_note: None,
            created_at: 1,
        }
    }

    #[test]
    fn status_migration_backfills_only_abstained_traces() {
        use lumen_core::events::AnswerStatus;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lumen.db");
        let s = Store::open(&path).unwrap();
        s.insert_trace(&answer_trace("old-abstained", true))
            .unwrap();
        s.insert_trace(&answer_trace("old-answered", false))
            .unwrap();
        drop(s);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP TABLE check_runs; DROP TABLE repo_tasks; DROP TABLE agent_tasks; DROP TABLE project_folders; DROP TABLE scheduled_tasks; ALTER TABLE messages DROP COLUMN imported; DROP VIEW learning_signals; DROP TRIGGER removed_documents_keep_no_signal; DROP TRIGGER deleted_documents_keep_no_signal; DROP TRIGGER deleted_conversations_keep_no_signal; DROP TRIGGER deleted_results_keep_no_signal; DROP TRIGGER deleted_projects_keep_no_signal; DROP TABLE learning_promotions; DROP INDEX exposures_by_document; DROP TABLE repository_commands; DROP TABLE repositories; DROP TABLE spending_limits; DROP TABLE model_usage; DROP TABLE skill_approvals; DROP TABLE tool_approvals; DROP TABLE project_tool_servers; DROP TABLE tool_servers; DROP TABLE actions; DROP TRIGGER removed_documents_support_no_fact; DROP TABLE fact_sources; DROP TABLE fact_events; DROP TABLE facts; DROP TRIGGER removed_documents_need_checks; DROP TABLE claim_evidence; DROP TABLE verdict_state; DROP TABLE verdict_events; DROP TABLE spans; DROP TABLE sync_runs; DROP TRIGGER new_documents_join_their_source; DROP TABLE source_items; DROP TABLE sources; DROP INDEX documents_removed; ALTER TABLE documents DROP COLUMN removed_at; DROP TABLE outputs; DROP TABLE output_versions; DROP TABLE connections; DROP TABLE message_traces; DROP TABLE messages; DROP TABLE conversations; DROP TABLE search_words; DROP TABLE search_entries; DROP TABLE project_collections; DROP TABLE projects; DROP TABLE workspaces; ALTER TABLE collections DROP COLUMN workspace_id; ALTER TABLE collections DROP COLUMN display_name; ALTER TABLE jobs DROP COLUMN owner_id; ALTER TABLE jobs DROP COLUMN host; ALTER TABLE jobs DROP COLUMN pid; ALTER TABLE jobs DROP COLUMN heartbeat_at; ALTER TABLE indexes DROP COLUMN owner_id; ALTER TABLE indexes DROP COLUMN host; ALTER TABLE indexes DROP COLUMN pid; ALTER TABLE indexes DROP COLUMN heartbeat_at; ALTER TABLE api_keys DROP COLUMN role; ALTER TABLE traces DROP COLUMN status; ALTER TABLE traces DROP COLUMN shown_answer; DROP TABLE share_ledger; DROP TABLE share_consents; DROP TABLE review_items; DROP TABLE app_settings; DROP TABLE judgements; DROP TABLE labellers; DROP TABLE signals; DROP TABLE artefacts; DROP TABLE champions; DROP TABLE learn_events; DROP TABLE regression_cases; DROP TABLE holdouts; DROP TABLE claims; ALTER TABLE traces DROP COLUMN repairs; ALTER TABLE traces DROP COLUMN completeness_note; PRAGMA user_version = 6;",
        )
        .unwrap();
        drop(conn);
        let s = Store::open(&path).unwrap();
        let old = s.trace("old-abstained").unwrap().unwrap();
        assert_eq!(old.status, Some(AnswerStatus::Abstained));
        assert_eq!(old.shown_answer, None);
        assert_eq!(s.trace("old-answered").unwrap().unwrap().status, None);
        let mut fresh = answer_trace("new", false);
        fresh.status = Some(AnswerStatus::Verified);
        fresh.shown_answer = Some("shown".into());
        s.insert_trace(&fresh).unwrap();
        let read = s.trace("new").unwrap().unwrap();
        assert_eq!(read.status, Some(AnswerStatus::Verified));
        assert_eq!(read.shown_answer.as_deref(), Some("shown"));
        let summary = s.traces(None, 10).unwrap();
        assert!(
            summary
                .iter()
                .any(|t| t.id == "new" && t.status == Some(AnswerStatus::Verified))
        );
    }
}
