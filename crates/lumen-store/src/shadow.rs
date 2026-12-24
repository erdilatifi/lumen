use lumen_core::Result;
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};

use crate::adapter::{quotes_from, training_data_kept};
use crate::artefacts::{NewArtefact, artefact_id};
use crate::learning::claim_row;
use crate::meta::{Store, collect, db, to_json};

pub(crate) const SHADOW_KIND: &str = "verifier_shadow";
const SCOPE: &str = "deployment";
const DAY_MS: i64 = 86_400_000;
pub const SHADOW_CLAIMS: usize = 500;
pub const SHADOW_DAYS: i64 = 14;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShadowTarget {
    pub artefact_id: String,
    pub backend: String,
    pub onnx_sha256: String,
    pub since: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShadowPending {
    pub claim_id: String,
    pub claim: String,
    pub premises: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowOutcome {
    pub champion_score: f64,
    pub candidate_score: f64,
    pub champion_supported: bool,
    pub candidate_supported: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShadowScore {
    pub claim_id: String,
    pub outcome: Option<ShadowOutcome>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShadowReport {
    pub target: Option<ShadowTarget>,
    pub scored: usize,
    pub skipped: usize,
    pub flips: usize,
    pub disagreement_rate: Option<f64>,
    pub days: i64,
    pub ready: bool,
    pub flips_labelled: usize,
    pub candidate_right: usize,
    pub champion_right: usize,
}

impl Store {
    pub fn set_shadow(
        &self,
        backend: &str,
        onnx_sha256: &str,
        base_model: &str,
        data_sha256: Option<&str>,
        now: i64,
    ) -> Result<String> {
        let data_sha256 = data_sha256.unwrap_or_default();
        let new = NewArtefact {
            kind: SHADOW_KIND,
            scope: SCOPE,
            base_model,
            train_labels_hash: data_sha256,
            payload: json!({ "backend": backend, "onnx_sha256": onnx_sha256 }),
            gate_report: None,
        };
        let id = artefact_id(&new);
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        if !data_sha256.is_empty() {
            training_data_kept(&tx, data_sha256)?;
        }
        tx.execute(
            "UPDATE artefacts SET status = 'retired', status_at = ?3
             WHERE kind = ?1 AND scope = ?2 AND status = 'shadow'",
            params![SHADOW_KIND, SCOPE, now],
        )
        .map_err(db)?;
        tx.execute(
            "INSERT OR IGNORE INTO artefacts (id, kind, scope, parent_id, base_model, train_labels_hash,
             status, gate_report, path, created_at, status_at, payload)
             VALUES (?1, ?2, ?3, NULL, ?4, ?7, 'shadow', NULL, NULL, ?5, ?5, ?6)",
            params![
                id,
                SHADOW_KIND,
                SCOPE,
                base_model,
                now,
                to_json(&new.payload),
                data_sha256
            ],
        )
        .map_err(db)?;
        tx.execute(
            "UPDATE artefacts SET status = 'shadow', status_at = ?2 WHERE id = ?1",
            params![id, now],
        )
        .map_err(db)?;
        tx.execute(
            "INSERT INTO champions (scope, kind, artefact_id, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (scope, kind) DO UPDATE SET artefact_id = ?3, updated_at = ?4",
            params![SCOPE, SHADOW_KIND, id, now],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(id)
    }

    pub fn clear_shadow(&self, now: i64) -> Result<bool> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        tx.execute(
            "UPDATE artefacts SET status = 'retired', status_at = ?3
             WHERE kind = ?1 AND scope = ?2 AND status = 'shadow'",
            params![SHADOW_KIND, SCOPE, now],
        )
        .map_err(db)?;
        let removed = tx
            .execute(
                "DELETE FROM champions WHERE scope = ?1 AND kind = ?2",
                params![SCOPE, SHADOW_KIND],
            )
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(removed > 0)
    }

    pub fn shadow_target(&self) -> Result<Option<ShadowTarget>> {
        let found = self
            .read()
            .query_row(
                "SELECT a.id, a.payload, c.updated_at FROM champions c
                 JOIN artefacts a ON a.id = c.artefact_id WHERE c.scope = ?1 AND c.kind = ?2",
                params![SCOPE, SHADOW_KIND],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(db)?;
        Ok(found.map(|(artefact_id, payload, since)| {
            let payload: Value = serde_json::from_str(&payload).unwrap_or(Value::Null);
            let text = |key: &str| payload[key].as_str().unwrap_or_default().to_string();
            ShadowTarget {
                artefact_id,
                backend: text("backend"),
                onnx_sha256: text("onnx_sha256"),
                since,
            }
        }))
    }

    pub fn claim_premises(&self, claim_id: &str) -> Result<Option<ShadowPending>> {
        let Some(c) = self.claim(claim_id)? else {
            return Ok(None);
        };
        let premises = self.trace(&c.trace_id)?.and_then(|t| quotes_from(&c, &t));
        Ok(Some(ShadowPending {
            claim_id: c.id,
            claim: c.claim_text,
            premises,
        }))
    }

    pub fn shadow_pending(
        &self,
        target: &ShadowTarget,
        champion_backend: &str,
        limit: usize,
    ) -> Result<Vec<ShadowPending>> {
        let claims = {
            let conn = self.read();
            let columns = crate::learning::CLAIM_SQL
                .trim_start_matches("SELECT ")
                .trim_end_matches(" FROM claims")
                .split(',')
                .map(|c| format!("c.{}", c.trim()))
                .collect::<Vec<_>>()
                .join(", ");
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT {columns} FROM claims c WHERE c.backend = ?1 AND c.created_at >= ?2
                     AND c.evidence <> '[]' AND NOT EXISTS (SELECT 1 FROM shadow_scores s
                     WHERE s.claim_id = c.id AND s.artefact_id = ?3)
                     ORDER BY c.created_at, c.id LIMIT ?4"
                ))
                .map_err(db)?;
            collect(
                stmt.query_map(
                    params![
                        champion_backend,
                        target.since,
                        target.artefact_id,
                        limit.min(i64::MAX as usize) as i64
                    ],
                    claim_row,
                )
                .map_err(db)?,
            )?
        };
        claims
            .into_iter()
            .map(|c| {
                let premises = self.trace(&c.trace_id)?.and_then(|t| quotes_from(&c, &t));
                Ok(ShadowPending {
                    claim_id: c.id,
                    claim: c.claim_text,
                    premises,
                })
            })
            .collect()
    }

    pub fn record_shadow(
        &self,
        artefact_id: &str,
        rows: &[ShadowScore],
        now: i64,
    ) -> Result<usize> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let mut flips = 0;
        for row in rows {
            let o = row.outcome;
            let flip = o.is_some_and(|o| o.champion_supported != o.candidate_supported);
            let added = tx
                .execute(
                    "INSERT OR IGNORE INTO shadow_scores (artefact_id, claim_id, champion_score,
                     candidate_score, champion_supported, candidate_supported, flip, scored_at)
                     SELECT ?1, id, ?3, ?4, ?5, ?6, ?7, ?8 FROM claims WHERE id = ?2",
                    params![
                        artefact_id,
                        row.claim_id,
                        o.map(|o| o.champion_score),
                        o.map(|o| o.candidate_score),
                        o.map(|o| o.champion_supported),
                        o.map(|o| o.candidate_supported),
                        flip,
                        now
                    ],
                )
                .map_err(db)?;
            if flip && added > 0 {
                flips += 1;
                tx.execute(
                    "UPDATE claims SET active_p = 1.0 WHERE id = ?1",
                    [&row.claim_id],
                )
                .map_err(db)?;
            }
        }
        tx.commit().map_err(db)?;
        Ok(flips)
    }

    pub fn shadow_report(&self, now: i64) -> Result<ShadowReport> {
        let Some(target) = self.shadow_target()? else {
            return Ok(ShadowReport {
                target: None,
                scored: 0,
                skipped: 0,
                flips: 0,
                disagreement_rate: None,
                days: 0,
                ready: false,
                flips_labelled: 0,
                candidate_right: 0,
                champion_right: 0,
            });
        };
        let conn = self.read();
        let count = |sql: &str| -> Result<usize> {
            conn.query_row(sql, [&target.artefact_id], |r| r.get::<_, i64>(0))
                .map(|n| n as usize)
                .map_err(db)
        };
        let scored = count(
            "SELECT count(*) FROM shadow_scores WHERE artefact_id = ?1 AND candidate_score IS NOT NULL",
        )?;
        let skipped = count(
            "SELECT count(*) FROM shadow_scores WHERE artefact_id = ?1 AND candidate_score IS NULL",
        )?;
        let flips =
            count("SELECT count(*) FROM shadow_scores WHERE artefact_id = ?1 AND flip = 1")?;
        let labelled = "SELECT count(*) FROM shadow_scores s JOIN claim_labels l
             ON l.claim_id = s.claim_id AND l.status = 'trusted' AND l.supported IS NOT NULL
             WHERE s.artefact_id = ?1 AND s.flip = 1";
        let flips_labelled = count(labelled)?;
        let candidate_right = count(&format!(
            "{labelled} AND s.candidate_supported = l.supported"
        ))?;
        let days = (now - target.since).max(0) / DAY_MS;
        Ok(ShadowReport {
            disagreement_rate: (scored > 0).then_some(flips as f64 / scored as f64),
            ready: scored >= SHADOW_CLAIMS || days >= SHADOW_DAYS,
            target: Some(target),
            scored,
            skipped,
            flips,
            days,
            flips_labelled,
            candidate_right,
            champion_right: flips_labelled - candidate_right,
        })
    }
}

#[cfg(test)]
mod tests {
    use lumen_core::events::StageTimings;

    use super::*;
    use crate::learning::{ClaimDraft, ClaimEvidence, ClaimRecord};
    use crate::{Sampling, TraceRecord};

    const BACKEND: &str = "base";

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, s)
    }

    fn seed(s: &Store, id: &str, created_at: i64, backend: &str) -> ClaimRecord {
        let trace: TraceRecord = serde_json::from_value(json!({
            "id": id, "collection_id": null, "index_id": null, "kind": "verify",
            "origin": "api", "query": "", "answer": null, "abstained": false,
            "confidence": null, "coverage": null, "top_score": null, "generator": null,
            "timings": StageTimings::default(), "hits": [],
            "sources": [{"tag": "p1", "document_id": "d", "revision": 1, "chunk_ids": [],
                         "start": 0, "end": 14, "text": "Logs are kept.", "tokens": 0, "score": 0.0}],
            "claims": [], "abstain": null, "status": null, "shown_answer": null,
            "created_at": created_at
        }))
        .unwrap();
        let claim = ClaimRecord::new(
            ClaimDraft {
                trace_id: id.into(),
                collection_id: None,
                sentence_index: 0,
                claim_text: "Logs are kept.".into(),
                evidence: vec![ClaimEvidence::new("d", None, 0, 14, "Logs are kept.")],
                verdict: "supported".into(),
                score: 0.9,
                scores: json!({}),
                model_id: "m".into(),
                backend: backend.into(),
                probability: 0.9,
                disagreement: false,
                created_at,
            },
            &Sampling::default(),
        );
        s.insert_trace_with_claims(&trace, std::slice::from_ref(&claim))
            .unwrap();
        claim
    }

    fn outcome(champion: bool, candidate: bool) -> Option<ShadowOutcome> {
        Some(ShadowOutcome {
            champion_score: 0.9,
            candidate_score: 0.1,
            champion_supported: champion,
            candidate_supported: candidate,
        })
    }

    #[test]
    fn only_the_champions_claims_made_after_the_pointer_are_pending() {
        let (_dir, s) = store();
        seed(&s, "old", 5, BACKEND);
        assert!(s.shadow_target().unwrap().is_none());
        s.set_shadow("cand", "abc", BACKEND, None, 10).unwrap();
        let target = s.shadow_target().unwrap().unwrap();
        assert_eq!(
            (target.backend.as_str(), target.onnx_sha256.as_str()),
            ("cand", "abc")
        );
        let new = seed(&s, "new", 11, BACKEND);
        seed(&s, "other", 12, "lexical");
        let pending = s.shadow_pending(&target, BACKEND, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].claim_id, new.id);
        assert_eq!(
            pending[0].premises.as_deref(),
            Some(&["Logs are kept.".to_string()][..])
        );
    }

    #[test]
    fn a_flip_becomes_active_and_is_reported_and_clearing_stops_it() {
        let (_dir, s) = store();
        s.set_shadow("cand", "abc", BACKEND, None, 1).unwrap();
        let target = s.shadow_target().unwrap().unwrap();
        let a = seed(&s, "a", 2, BACKEND);
        let b = seed(&s, "b", 3, BACKEND);
        let rows = [
            ShadowScore {
                claim_id: a.id.clone(),
                outcome: outcome(true, false),
            },
            ShadowScore {
                claim_id: b.id.clone(),
                outcome: outcome(true, true),
            },
        ];
        assert_eq!(s.record_shadow(&target.artefact_id, &rows, 4).unwrap(), 1);
        assert_eq!(s.record_shadow(&target.artefact_id, &rows, 5).unwrap(), 0);
        assert_eq!(s.claim(&a.id).unwrap().unwrap().active_p, 1.0);
        assert_eq!(s.claim(&b.id).unwrap().unwrap().active_p, b.active_p);
        assert_eq!(s.claim(&a.id).unwrap().unwrap().verdict, "supported");
        assert!(s.shadow_pending(&target, BACKEND, 10).unwrap().is_empty());
        let report = s.shadow_report(1 + SHADOW_DAYS * DAY_MS).unwrap();
        assert_eq!((report.scored, report.flips, report.ready), (2, 1, true));
        assert_eq!(report.disagreement_rate, Some(0.5));
        assert!(s.clear_shadow(6).unwrap());
        assert!(!s.clear_shadow(7).unwrap());
        assert_eq!(s.shadow_report(8).unwrap().target, None);
    }
}
