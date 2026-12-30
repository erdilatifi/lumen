use std::collections::BTreeSet;

use lumen_core::Result;
use rusqlite::params;
use serde::Serialize;
use serde_json::json;

use crate::learning::Holdout;
use crate::meta::{Store, collect, db, to_json};
use crate::scope_of;

const DEPLOYMENT: &str = "deployment";
pub(crate) const LABELS_DELETED: &str = "labels_deleted";
const FLAGGED: [&str; 3] = ["candidate", "shadow", "champion"];

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Forgotten {
    pub claims: usize,
    pub judgements: usize,
    pub signals: usize,
    pub flagged: Vec<String>,
    pub revoked: Vec<String>,
}

impl Store {
    pub fn forget_trace(&self, trace_id: &str, now: i64) -> Result<Option<Forgotten>> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let Some(trace) = self.trace(trace_id)? else {
            return Ok(None);
        };
        let claims = self.claims_for_trace(trace_id)?;
        let ids: Vec<&str> = claims.iter().map(|c| c.id.as_str()).collect();
        let mut judgements = 0;
        let mut labelled_from: Option<i64> = None;
        for claim in &claims {
            for j in self.judgements_for_claim(&claim.id)? {
                judgements += 1;
                labelled_from = Some(labelled_from.map_or(j.created_at, |t| t.min(j.created_at)));
            }
        }
        let ranked_from = crate::rerank::first_use(&tx, trace_id)?;
        let mut scopes: BTreeSet<String> = claims
            .iter()
            .map(|c| scope_of(c.collection_id.as_deref()))
            .collect();
        scopes.insert(scope_of(trace.collection_id.as_deref()));
        scopes.insert(DEPLOYMENT.to_string());
        scopes.extend(crate::project_ranking::scopes_of_trace(&tx, trace_id)?);
        let held: Vec<Holdout> = self
            .holdouts()?
            .into_iter()
            .filter(|h| h.claim_ids.iter().any(|c| ids.contains(&c.as_str())))
            .collect();
        let signals: usize = tx
            .query_row(
                "SELECT count(*) FROM signals WHERE trace_id = ?1",
                [trace_id],
                |r| r.get::<_, i64>(0),
            )
            .map_err(db)? as usize;
        let mut flagged = Vec::new();
        let mut revoked = Vec::new();
        if ranked_from.is_some() {
            let mut stmt = tx
                .prepare(
                    "SELECT id, status, kind FROM artefacts WHERE kind <> ?1
                     AND (scope IN (SELECT value FROM json_each(?2))
                          AND created_at >= CASE kind WHEN ?3 THEN ?4 ELSE ?5 END
                          OR kind = ?6 AND created_at >= ?5)
                     ORDER BY scope, created_at, id",
                )
                .map_err(db)?;
            let rows: Vec<(String, String, String)> = collect(
                stmt.query_map(
                    params![
                        crate::RECIPE,
                        to_json(&scopes),
                        crate::RERANKER,
                        ranked_from,
                        labelled_from,
                        crate::CALIBRATION
                    ],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .map_err(db)?,
            )?;
            drop(stmt);
            for (id, status, _) in rows.into_iter().filter(|(_, s, kind)| {
                FLAGGED.contains(&s.as_str()) || (kind == crate::DISPLAY && s == "rolled_back")
            }) {
                let unmade = if status == "champion" {
                    "revoked"
                } else {
                    "rejected"
                };
                tx.execute(
                    "UPDATE artefacts SET status = ?2, status_at = ?3 WHERE id = ?1",
                    params![id, unmade, now],
                )
                .map_err(db)?;
                tx.execute("DELETE FROM champions WHERE artefact_id = ?1", [&id])
                    .map_err(db)?;
                if status == "champion" {
                    revoked.push(id.clone());
                }
                flagged.push(id);
            }
        }
        for h in held {
            let kept: Vec<&String> = h
                .claim_ids
                .iter()
                .filter(|c| !ids.contains(&c.as_str()))
                .collect();
            tx.execute(
                "UPDATE holdouts SET claim_ids = ?2 WHERE id = ?1",
                params![h.id, to_json(&kept)],
            )
            .map_err(db)?;
        }
        for id in &ids {
            tx.execute("DELETE FROM regression_cases WHERE claim_id = ?1", [id])
                .map_err(db)?;
        }
        if ranked_from.is_some() {
            tx.execute(
                "DELETE FROM chunk_support WHERE chunk_id IN
                 (SELECT chunk_id FROM retrieval_exposures WHERE trace_id = ?1)",
                [trace_id],
            )
            .map_err(db)?;
        }
        tx.execute("DELETE FROM traces WHERE id = ?1", [trace_id])
            .map_err(db)?;
        crate::evidence::drop_unused_spans(&tx)?;
        Self::refresh_memory_gates_in(&tx, now)?;
        if !flagged.is_empty() {
            let id = crate::learning::hash(format!("forget\0{trace_id}\0{now}").as_bytes());
            tx.execute(
                "INSERT OR IGNORE INTO learn_events (id, scope, kind, detail, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    id,
                    DEPLOYMENT,
                    LABELS_DELETED,
                    to_json(&json!({ "flagged": flagged, "revoked": revoked })),
                    now
                ],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)?;
        Ok(Some(Forgotten {
            claims: claims.len(),
            judgements,
            signals,
            flagged,
            revoked,
        }))
    }

    pub fn anonymise_labeller(&self, labeller: &str) -> Result<bool> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let principal: Option<String> = tx
            .query_row(
                "SELECT principal FROM labellers WHERE id = ?1 OR principal = ?1 ORDER BY principal IS NULL LIMIT 1",
                [labeller],
                |r| r.get(0),
            )
            .map_err(db)
            .ok()
            .flatten();
        let changed = tx
            .execute(
                "UPDATE labellers SET principal = NULL WHERE (id = ?1 OR principal = ?1) AND principal IS NOT NULL",
                [labeller],
            )
            .map_err(db)?;
        if let Some(principal) = principal {
            tx.execute(
                "UPDATE claims SET asker = NULL WHERE asker = ?1",
                [principal],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)?;
        Ok(changed > 0)
    }
}
