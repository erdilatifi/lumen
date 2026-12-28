use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use lumen_core::remap::{Follower, Remap};
use lumen_core::span::Anchor;
use lumen_core::temporal::Timeline;
use lumen_core::text::CharMap;
use lumen_core::{Error, Result, content_hash, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::conversation::stored_names;
use crate::meta::{Store, collect, db, to_json};
use crate::new_id;

mod lineage;
mod links;
mod older;
mod waiting;

pub use lineage::{AnswerChange, ChangedAnswer, LinkedDocument};
pub(crate) use links::{find_places, link_claims};
pub use older::OLDER_ANSWERS;
pub use waiting::{WaitingClaim, WaitingDocument};

const SUPPORTED: &str = "supported";
const CLAIM_IN_WORKSPACE: &str = "((c.collection_id IS NULL AND ?1 = 'local')
    OR c.collection_id IN (SELECT id FROM collections WHERE workspace_id = ?1))";

stored_names!(EvidenceRole {
    Support = "support",
    Contradict = "contradict",
    Context = "context"
});
stored_names!(VerdictState { Dirty = "dirty", Live = "live", Withdrawn = "withdrawn" });
stored_names!(VerdictReason {
    Checked = "checked",
    DocumentChanged = "document_changed",
    PlaceChanged = "place_changed",
    PlaceVanished = "place_vanished",
    DocumentRemoved = "document_removed"
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    Unknown,
    Supported,
    NeedsCheck,
    Withdrawn,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub document_id: String,
    pub revision: u32,
    pub start: usize,
    pub end: usize,
    pub role: EvidenceRole,
    pub score: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckedBy {
    pub checker_id: String,
    pub calibration_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CheckResult {
    Supported(Vec<Place>),
    NotSupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    pub claim_id: String,
    pub state: VerdictState,
    pub reason: VerdictReason,
    pub checker_id: String,
    pub calibration_id: Option<String>,
    pub decided_at: i64,
    pub last_event: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerdictEvent {
    pub id: i64,
    pub claim_id: String,
    pub old_state: Option<VerdictState>,
    pub new_state: VerdictState,
    pub reason: VerdictReason,
    pub document_id: Option<String>,
    pub document_revision: Option<u32>,
    pub created_at: i64,
}

struct LinkedSpan {
    id: String,
    workspace: String,
    start: usize,
    end: usize,
}

fn verdict_row(r: &Row) -> rusqlite::Result<Verdict> {
    Ok(Verdict {
        claim_id: r.get(0)?,
        state: VerdictState::parse(&r.get::<_, String>(1)?)?,
        reason: VerdictReason::parse(&r.get::<_, String>(2)?)?,
        checker_id: r.get(3)?,
        calibration_id: r.get(4)?,
        decided_at: r.get(5)?,
        last_event: r.get(6)?,
    })
}

fn event_row(r: &Row) -> rusqlite::Result<VerdictEvent> {
    let old: Option<String> = r.get(2)?;
    Ok(VerdictEvent {
        id: r.get(0)?,
        claim_id: r.get(1)?,
        old_state: old.as_deref().map(VerdictState::parse).transpose()?,
        new_state: VerdictState::parse(&r.get::<_, String>(3)?)?,
        reason: VerdictReason::parse(&r.get::<_, String>(4)?)?,
        document_id: r.get(5)?,
        document_revision: r.get(6)?,
        created_at: r.get(7)?,
    })
}

fn verdict_sql(rest: &str) -> String {
    format!(
        "SELECT v.claim_id, v.state, v.reason, v.checker_id, v.calibration_id, v.decided_at,
         (SELECT MAX(e.id) FROM verdict_events e WHERE e.claim_id = v.claim_id)
         FROM verdict_state v JOIN claims c ON c.id = v.claim_id WHERE {CLAIM_IN_WORKSPACE} AND {rest}"
    )
}

fn find_verdict(conn: &Connection, workspace: &str, claim: &str) -> Result<Option<Verdict>> {
    conn.query_row(
        &verdict_sql("v.claim_id = ?2"),
        [workspace, claim],
        verdict_row,
    )
    .optional()
    .map_err(db)
}

fn missing_claim(id: &str) -> Error {
    Error::NotFound(format!("claim '{id}'"))
}

fn first_verdict(conn: &Connection, workspace: &str, claim: &str) -> Result<String> {
    conn.query_row(
        &format!("SELECT c.verdict FROM claims c WHERE {CLAIM_IN_WORKSPACE} AND c.id = ?2"),
        [workspace, claim],
        |r| r.get(0),
    )
    .optional()
    .map_err(db)?
    .ok_or_else(|| missing_claim(claim))
}

pub(crate) fn add_span(
    conn: &Connection,
    workspace: &str,
    document: &str,
    revision: u32,
    (start, end): (usize, usize),
    anchor: &Anchor,
) -> Result<String> {
    conn.execute(
        "INSERT INTO spans (id, workspace_id, document_id, revision, start, \"end\", text_hash, prefix_hash, suffix_hash, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) ON CONFLICT(document_id, revision, start, \"end\") DO NOTHING",
        params![
            new_id(),
            workspace,
            document,
            revision,
            start as i64,
            end as i64,
            anchor.content_hash,
            content_hash(&anchor.prefix),
            content_hash(&anchor.suffix),
            now_ms()
        ],
    )
    .map_err(db)?;
    conn.query_row(
        "SELECT id FROM spans WHERE document_id = ?1 AND revision = ?2 AND start = ?3 AND \"end\" = ?4 AND workspace_id = ?5",
        params![document, revision, start as i64, end as i64, workspace],
        |r| r.get(0),
    )
    .map_err(db)
}

fn current_anchor(
    conn: &Connection,
    workspace: &str,
    document: &str,
    checked_revision: u32,
    (start, end): (usize, usize),
) -> Result<Anchor> {
    let (revision, removed, text): (u32, bool, String) = conn
        .query_row(
            "SELECT d.revision, d.removed_at IS NOT NULL, d.text FROM documents d
             JOIN collections k ON k.id = d.collection_id WHERE k.workspace_id = ?1 AND d.id = ?2",
            [workspace, document],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::NotFound(format!("document '{document}'")))?;
    if removed || revision != checked_revision {
        return Err(Error::Invalid(format!(
            "document '{document}' has changed since the check"
        )));
    }
    if start >= end || end > CharMap::new(&text).char_len() {
        return Err(Error::Invalid(format!(
            "{start}..{end} is not a place in document '{document}'"
        )));
    }
    Ok(Anchor::capture(&text, start, end))
}

pub(crate) fn current_span(
    conn: &Connection,
    workspace: &str,
    document: &str,
    checked_revision: u32,
    range: (usize, usize),
) -> Result<String> {
    let anchor = current_anchor(conn, workspace, document, checked_revision, range)?;
    add_span(conn, workspace, document, checked_revision, range, &anchor)
}

fn add_place(
    conn: &Connection,
    workspace: &str,
    claim: &str,
    place: &Place,
    anchor: &Anchor,
    checker: &str,
) -> Result<String> {
    let span = add_span(
        conn,
        workspace,
        &place.document_id,
        place.revision,
        (place.start, place.end),
        anchor,
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO claim_evidence (claim_id, span_id, role, score, checker_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![claim, span, place.role.as_str(), place.score, checker],
    )
    .map_err(db)?;
    Ok(span)
}

fn link_places(
    conn: &Connection,
    workspace: &str,
    claim: &str,
    places: &[Place],
    checker: &str,
) -> Result<()> {
    if !places.iter().any(|p| p.role == EvidenceRole::Support) {
        return Err(Error::Invalid(
            "a supported sentence needs a place that supports it".into(),
        ));
    }
    conn.execute("DELETE FROM claim_evidence WHERE claim_id = ?1", [claim])
        .map_err(db)?;
    for place in places {
        let anchor = current_anchor(
            conn,
            workspace,
            &place.document_id,
            place.revision,
            (place.start, place.end),
        )?;
        add_place(conn, workspace, claim, place, &anchor, checker)?;
    }
    Ok(())
}

fn decide(
    conn: &Connection,
    claim: &str,
    from: Option<VerdictState>,
    to: VerdictState,
    by: &CheckedBy,
) -> Result<()> {
    let now = now_ms();
    conn.execute(
        "INSERT INTO verdict_state (claim_id, state, reason, checker_id, calibration_id, decided_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(claim_id) DO UPDATE SET state = excluded.state, reason = excluded.reason,
         checker_id = excluded.checker_id, calibration_id = excluded.calibration_id, decided_at = excluded.decided_at",
        params![
            claim,
            to.as_str(),
            VerdictReason::Checked.as_str(),
            by.checker_id,
            by.calibration_id,
            now
        ],
    )
    .map_err(db)?;
    conn.execute(
        "INSERT INTO verdict_events (claim_id, old_state, new_state, reason, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            claim,
            from.map(VerdictState::as_str),
            to.as_str(),
            VerdictReason::Checked.as_str(),
            now
        ],
    )
    .map_err(db)?;
    Ok(())
}

fn live_spans(conn: &Connection, document: &str) -> Result<Vec<LinkedSpan>> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT s.id, s.workspace_id, s.start, s.\"end\" FROM spans s
             JOIN claim_evidence e ON e.span_id = s.id JOIN verdict_state v ON v.claim_id = e.claim_id
             WHERE s.document_id = ?1 AND s.workspace_id = (SELECT k.workspace_id FROM documents d
                 JOIN collections k ON k.id = d.collection_id WHERE d.id = ?1)
             AND v.state = 'live' ORDER BY s.start, s.\"end\"",
        )
        .map_err(db)?;
    collect(
        stmt.query_map([document], |r| {
            Ok(LinkedSpan {
                id: r.get(0)?,
                workspace: r.get(1)?,
                start: r.get::<_, i64>(2)? as usize,
                end: r.get::<_, i64>(3)? as usize,
            })
        })
        .map_err(db)?,
    )
}

fn mark_dirty(
    conn: &Connection,
    span: &str,
    reason: VerdictReason,
    (document, revision): (&str, u32),
    now: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO verdict_events (claim_id, old_state, new_state, reason, document_id, document_revision, created_at)
         SELECT claim_id, state, 'dirty', ?2, ?3, ?4, ?5 FROM verdict_state
         WHERE state = 'live' AND claim_id IN (SELECT claim_id FROM claim_evidence WHERE span_id = ?1)",
        params![span, reason.as_str(), document, revision, now],
    )
    .map_err(db)?;
    conn.execute(
        "UPDATE verdict_state SET state = 'dirty', reason = ?2, decided_at = ?3
         WHERE state = 'live' AND claim_id IN (SELECT claim_id FROM claim_evidence WHERE span_id = ?1)",
        params![span, reason.as_str(), now],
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
    conn.execute(
        "INSERT INTO verdict_events (claim_id, old_state, new_state, reason, document_id, document_revision, created_at)
         SELECT claim_id, state, state, ?2, ?1, ?3, ?4 FROM verdict_state
         WHERE state = 'dirty' AND claim_id IN (SELECT e.claim_id FROM spans s
             JOIN claim_evidence e ON e.span_id = s.id
             WHERE s.document_id = ?1 AND s.workspace_id = (SELECT k.workspace_id FROM documents d
                 JOIN collections k ON k.id = d.collection_id WHERE d.id = ?1))",
        params![document, VerdictReason::DocumentChanged.as_str(), revision, now],
    )
    .map_err(db)?;
    let spans = live_spans(conn, document)?;
    if spans.is_empty() {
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
    let mut kept = Vec::new();
    let mut taken = HashSet::new();
    for span in &spans {
        let reason = match places.follow(span.start, span.end) {
            Remap::Exact { start, end } | Remap::Moved { start, end }
                if taken.insert((start, end)) =>
            {
                kept.push((span, (start, end)));
                continue;
            }
            Remap::Changed { .. } => VerdictReason::PlaceChanged,
            _ => VerdictReason::PlaceVanished,
        };
        mark_dirty(conn, &span.id, reason, (document, revision), now)?;
    }
    for (span, range) in kept {
        let anchor = places.anchor(range.0, range.1);
        let id = add_span(conn, &span.workspace, document, revision, range, &anchor)?;
        conn.execute(
            "UPDATE claim_evidence SET span_id = ?2 WHERE span_id = ?1
             AND EXISTS (SELECT 1 FROM verdict_state v WHERE v.claim_id = claim_evidence.claim_id AND v.state = 'live')",
            [&span.id, &id],
        )
        .map_err(db)?;
    }
    Ok(())
}

pub(crate) fn drop_unused_spans(conn: &Connection) -> Result<()> {
    conn.execute(
        "DELETE FROM spans WHERE NOT EXISTS (SELECT 1 FROM claim_evidence e WHERE e.span_id = spans.id)
         AND NOT EXISTS (SELECT 1 FROM fact_sources l WHERE l.span_id = spans.id)",
        [],
    )
    .map_err(db)?;
    Ok(())
}

impl Store {
    pub fn record_support(
        &self,
        workspace: &str,
        claim: &str,
        places: &[Place],
        by: &CheckedBy,
    ) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        if first_verdict(&tx, workspace, claim)? != SUPPORTED {
            return Err(Error::Invalid(format!("claim '{claim}' is not supported")));
        }
        if find_verdict(&tx, workspace, claim)?.is_some() {
            return Err(Error::Invalid(format!(
                "claim '{claim}' already has a verdict"
            )));
        }
        link_places(&tx, workspace, claim, places, &by.checker_id)?;
        decide(&tx, claim, None, VerdictState::Live, by)?;
        tx.commit().map_err(db)
    }

    pub fn finish_check(
        &self,
        workspace: &str,
        claim: &str,
        last_event: i64,
        result: &CheckResult,
        by: &CheckedBy,
    ) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let found = find_verdict(&tx, workspace, claim)?.ok_or_else(|| missing_claim(claim))?;
        if found.state != VerdictState::Dirty {
            return Err(Error::Invalid(format!(
                "claim '{claim}' is not waiting for a check"
            )));
        }
        if found.last_event != last_event {
            return Err(Error::Invalid(format!(
                "the evidence of claim '{claim}' has changed since the check"
            )));
        }
        let to = match result {
            CheckResult::Supported(places) => {
                link_places(&tx, workspace, claim, places, &by.checker_id)?;
                VerdictState::Live
            }
            CheckResult::NotSupported => VerdictState::Withdrawn,
        };
        decide(&tx, claim, Some(found.state), to, by)?;
        tx.commit().map_err(db)
    }

    pub fn verdict(&self, workspace: &str, claim: &str) -> Result<Option<Verdict>> {
        find_verdict(&self.read(), workspace, claim)
    }

    pub fn support(&self, workspace: &str, claim: &str) -> Result<Support> {
        let claims = [claim.to_string()];
        let found = self.supports(workspace, &claims)?.remove(claim);
        Ok(found.unwrap_or(Support::Unknown))
    }

    pub fn supports(&self, workspace: &str, claims: &[String]) -> Result<HashMap<String, Support>> {
        let found: Vec<(String, String, bool)> = {
            let conn = self.read();
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT v.claim_id, v.state,
                     EXISTS (SELECT 1 FROM claim_evidence e WHERE e.claim_id = v.claim_id AND e.role = 'support')
                     AND NOT EXISTS (SELECT 1 FROM claim_evidence e JOIN spans s ON s.id = e.span_id
                         JOIN documents d ON d.id = s.document_id
                         WHERE e.claim_id = v.claim_id
                         AND s.workspace_id = ?1 AND (d.revision <> s.revision OR d.removed_at IS NOT NULL))
                     FROM verdict_state v JOIN claims c ON c.id = v.claim_id
                     WHERE {CLAIM_IN_WORKSPACE} AND v.claim_id IN (SELECT value FROM json_each(?2))"
                ))
                .map_err(db)?;
            collect(
                stmt.query_map(params![workspace, to_json(&claims)], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .map_err(db)?,
            )?
        };
        let mut supports = HashMap::new();
        let mut holding = Vec::new();
        for (claim, state, current) in found {
            let support = match VerdictState::parse(&state).map_err(db)? {
                VerdictState::Live if current => {
                    holding.push(claim.clone());
                    Support::Supported
                }
                VerdictState::Withdrawn => Support::Withdrawn,
                _ => Support::NeedsCheck,
            };
            supports.insert(claim, support);
        }
        for claim in self.claims_past_their_date(workspace, &holding)? {
            supports.insert(claim, Support::NeedsCheck);
        }
        Ok(supports)
    }

    fn claims_past_their_date(&self, workspace: &str, claims: &[String]) -> Result<Vec<String>> {
        let documents: Vec<(String, String, String, String)> = {
            let conn = self.read();
            let mut stmt = conn
                .prepare(
                    "SELECT DISTINCT e.claim_id, d.collection_id, d.id, d.uri FROM claim_evidence e
                     JOIN spans s ON s.id = e.span_id JOIN documents d ON d.id = s.document_id
                     WHERE e.claim_id IN (SELECT value FROM json_each(?1)) AND s.workspace_id = ?2",
                )
                .map_err(db)?;
            collect(
                stmt.query_map(params![to_json(&claims), workspace], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })
                .map_err(db)?,
            )?
        };
        let now = now_ms();
        let mut timelines = HashMap::new();
        let mut past = Vec::new();
        for (claim, collection, id, uri) in documents {
            let timeline = match timelines.entry(collection) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => {
                    let dated = self.dated(new.key(), None)?;
                    new.insert(Timeline::valid_at(&dated, now))
                }
            };
            if timeline.absent.contains(&id) || timeline.stale(&id, &uri) {
                past.push(claim);
            }
        }
        Ok(past)
    }

    pub fn dirty_claims(&self, workspace: &str, limit: usize) -> Result<Vec<Verdict>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&verdict_sql(
                "v.state = 'dirty' ORDER BY v.decided_at, v.claim_id LIMIT ?2",
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(params![workspace, limit as i64], verdict_row)
                .map_err(db)?,
        )
    }

    pub fn claim_places(&self, workspace: &str, claim: &str) -> Result<Vec<Place>> {
        let conn = self.read();
        first_verdict(&conn, workspace, claim)?;
        let mut stmt = conn
            .prepare(
                "SELECT s.document_id, s.revision, s.start, s.\"end\", e.role, e.score
                 FROM claim_evidence e JOIN spans s ON s.id = e.span_id
                 WHERE e.claim_id = ?1 AND s.workspace_id = ?2 ORDER BY s.document_id, s.start, s.\"end\", e.role",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([claim, workspace], |r| {
                Ok(Place {
                    document_id: r.get(0)?,
                    revision: r.get(1)?,
                    start: r.get::<_, i64>(2)? as usize,
                    end: r.get::<_, i64>(3)? as usize,
                    role: EvidenceRole::parse(&r.get::<_, String>(4)?)?,
                    score: r.get(5)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn verdict_events(&self, workspace: &str, claim: &str) -> Result<Vec<VerdictEvent>> {
        let conn = self.read();
        first_verdict(&conn, workspace, claim)?;
        let mut stmt = conn
            .prepare(
                "SELECT id, claim_id, old_state, new_state, reason, document_id, document_revision, created_at
                 FROM verdict_events WHERE claim_id = ?1 ORDER BY id",
            )
            .map_err(db)?;
        collect(stmt.query_map([claim], event_row).map_err(db)?)
    }
}

#[cfg(test)]
mod tests;
