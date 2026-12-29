use lumen_core::{Result, now_ms};
use lumen_stats::labels::BANDS;
use rusqlite::{OptionalExtension, Row, params};
use serde_json::Value;

use crate::learning::{
    CLAIM_SQL, ClaimRecord, Judgement, LabelStream, Labeller, claim_row, judgement_row,
};
use crate::meta::{Store, collect, db, to_json};
use crate::new_id;

#[derive(Debug, Clone, PartialEq)]
pub struct ReviewItemRow {
    pub id: String,
    pub labeller_id: String,
    pub claim_id: String,
    pub stream: LabelStream,
    pub control_kind: Option<String>,
    pub control_truth: Option<String>,
    pub shown: Value,
    pub served_at: i64,
    pub answered_at: Option<i64>,
    pub outcome: Option<String>,
    pub difficulty_band: Option<u8>,
}

impl ReviewItemRow {
    pub fn new(
        labeller_id: impl Into<String>,
        claim_id: impl Into<String>,
        stream: LabelStream,
        shown: Value,
    ) -> Self {
        Self {
            id: new_id(),
            labeller_id: labeller_id.into(),
            claim_id: claim_id.into(),
            stream,
            control_kind: None,
            control_truth: None,
            shown,
            served_at: now_ms(),
            answered_at: None,
            outcome: None,
            difficulty_band: None,
        }
    }

    pub fn is_control(&self) -> bool {
        self.stream == LabelStream::Control
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ServedBands {
    pub real: [u64; BANDS],
    pub controls: [u64; BANDS],
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub claim: ClaimRecord,
    pub nominated: bool,
    pub blind_labels: usize,
    pub flip: bool,
}

const ITEM_SQL: &str = "SELECT id, labeller_id, claim_id, stream, control_kind, control_truth, shown, served_at, answered_at,
    outcome, difficulty_band FROM review_items";

fn item_row(r: &Row) -> rusqlite::Result<ReviewItemRow> {
    let shown: String = r.get(6)?;
    Ok(ReviewItemRow {
        id: r.get(0)?,
        labeller_id: r.get(1)?,
        claim_id: r.get(2)?,
        stream: LabelStream::read(r, 3)?,
        control_kind: r.get(4)?,
        control_truth: r.get(5)?,
        shown: serde_json::from_str(&shown).unwrap_or(Value::Null),
        served_at: r.get(7)?,
        answered_at: r.get(8)?,
        outcome: r.get(9)?,
        difficulty_band: r.get::<_, Option<i64>>(10)?.map(|b| b as u8),
    })
}

fn unjudged(alias: &str) -> String {
    format!(
        "NOT EXISTS (SELECT 1 FROM judgements j WHERE j.claim_id = {alias}.id AND j.labeller_id = ?1)
         AND NOT EXISTS (SELECT 1 FROM review_items r WHERE r.claim_id = {alias}.id AND r.labeller_id = ?1)"
    )
}

impl Store {
    pub fn labeller_for_principal(&self, principal: &str) -> Result<Labeller> {
        let conn = self.write();
        conn.execute(
            "INSERT OR IGNORE INTO labellers (id, principal, created_at) VALUES (?1, ?2, ?3)",
            params![new_id(), principal, now_ms()],
        )
        .map_err(db)?;
        conn.query_row(
            "SELECT id, principal, created_at FROM labellers WHERE principal = ?1",
            [principal],
            |r| {
                Ok(Labeller {
                    id: r.get(0)?,
                    principal: r.get(1)?,
                    created_at: r.get(2)?,
                })
            },
        )
        .map_err(db)
    }

    pub fn register_labeller(&self, id: &str, principal: &str) -> Result<()> {
        self.write()
            .execute(
                "INSERT OR IGNORE INTO labellers (id, principal, created_at) VALUES (?1, ?2, ?3)",
                params![id, principal, now_ms()],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        self.read()
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                [key],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.write()
            .execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn agree_on_setting(&self, key: &str, known: Option<&str>, new: &str) -> Result<String> {
        let conn = self.write();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value WHERE value IS ?3",
            params![key, new, known],
        )
        .map_err(db)?;
        conn.query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [key],
            |r| r.get(0),
        )
        .map_err(db)
    }

    pub fn raise_active_probability(&self, claim_id: &str, p: f64) -> Result<()> {
        self.write()
            .execute(
                "UPDATE claims SET active_p = max(active_p, ?2) WHERE id = ?1",
                params![claim_id, p],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn claim_asker(&self, claim_id: &str) -> Result<Option<String>> {
        Ok(self.claim(claim_id)?.and_then(|c| c.asker))
    }

    pub fn judged_claim_texts(&self, labeller_id: &str) -> Result<Vec<String>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT c.claim_text FROM judgements j JOIN claims c ON c.id = j.claim_id
                 WHERE j.labeller_id = ?1 AND j.label_type = 'human'",
            )
            .map_err(db)?;
        let rows = stmt
            .query_map(params![labeller_id], |r| r.get::<_, String>(0))
            .map_err(db)?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(db)
    }

    pub fn inline_judgement(&self, claim_id: &str, labeller_id: &str) -> Result<Option<Judgement>> {
        let conn = self.read();
        conn.query_row(
            &format!(
                "{} WHERE claim_id = ?1 AND labeller_id = ?2 AND review_mode = 'inline'",
                crate::learning::JUDGEMENT_SELECT
            ),
            params![claim_id, labeller_id],
            judgement_row,
        )
        .optional()
        .map_err(db)
    }

    pub fn open_review_item(&self, labeller_id: &str) -> Result<Option<ReviewItemRow>> {
        self.read()
            .query_row(
                &format!(
                    "{ITEM_SQL} WHERE labeller_id = ?1 AND answered_at IS NULL ORDER BY served_at, id LIMIT 1"
                ),
                [labeller_id],
                item_row,
            )
            .optional()
            .map_err(db)
    }

    pub fn review_item(&self, id: &str) -> Result<Option<ReviewItemRow>> {
        self.read()
            .query_row(&format!("{ITEM_SQL} WHERE id = ?1"), [id], item_row)
            .optional()
            .map_err(db)
    }

    pub fn review_items_for_labeller(&self, labeller_id: &str) -> Result<Vec<ReviewItemRow>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{ITEM_SQL} WHERE labeller_id = ?1 ORDER BY served_at, id"
            ))
            .map_err(db)?;
        collect(stmt.query_map([labeller_id], item_row).map_err(db)?)
    }

    pub fn review_answered_since(&self, labeller_id: &str, since: i64) -> Result<usize> {
        self.read()
            .query_row(
                "SELECT count(*) FROM review_items WHERE labeller_id = ?1 AND answered_at >= ?2",
                params![labeller_id, since],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n as usize)
            .map_err(db)
    }

    pub fn review_served(&self, labeller_id: &str) -> Result<usize> {
        self.read()
            .query_row(
                "SELECT count(*) FROM review_items WHERE labeller_id = ?1",
                [labeller_id],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n as usize)
            .map_err(db)
    }

    pub fn review_candidates(&self, labeller_id: &str, scan: usize) -> Result<Vec<Candidate>> {
        let conn = self.read();
        let claim_columns = CLAIM_SQL
            .trim_start_matches("SELECT ")
            .trim_end_matches(" FROM claims");
        let columns = claim_columns
            .split(',')
            .map(|c| format!("c.{}", c.trim()))
            .collect::<Vec<_>>()
            .join(", ");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {columns},
                    (EXISTS (SELECT 1 FROM signals s WHERE s.claim_id = c.id AND s.kind = 'nominated')
                     OR EXISTS (SELECT 1 FROM judgements j WHERE j.claim_id = c.id AND j.review_mode = 'inline'
                                AND j.label_type = 'human')),
                    (SELECT count(*) FROM judgements j WHERE j.claim_id = c.id AND j.review_mode = 'blind'
                     AND j.label_type = 'human'),
                    EXISTS (SELECT 1 FROM shadow_scores f JOIN champions p ON p.artefact_id = f.artefact_id
                            WHERE p.kind = 'verifier_shadow' AND f.claim_id = c.id AND f.flip = 1) AS flip
                 FROM claims c WHERE {} ORDER BY flip DESC, c.created_at DESC, c.id LIMIT ?2",
                unjudged("c")
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(
                params![labeller_id, scan.min(i64::MAX as usize) as i64],
                |r| {
                    Ok(Candidate {
                        claim: claim_row(r)?,
                        nominated: r.get::<_, i64>(19)? != 0,
                        blind_labels: r.get::<_, i64>(20)? as usize,
                        flip: r.get::<_, i64>(21)? != 0,
                    })
                },
            )
            .map_err(db)?,
        )
    }

    pub fn control_bases(
        &self,
        labeller_id: &str,
        principal: Option<&str>,
        scan: usize,
    ) -> Result<Vec<ClaimRecord>> {
        let conn = self.read();
        let columns = CLAIM_SQL
            .trim_start_matches("SELECT ")
            .trim_end_matches(" FROM claims")
            .split(',')
            .map(|c| format!("c.{}", c.trim()))
            .collect::<Vec<_>>()
            .join(", ");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {columns} FROM claims c WHERE c.verdict = 'supported' AND c.evidence <> '[]'
                 AND {} AND (c.asker IS NULL OR ?3 IS NULL OR c.asker <> ?3)
                 ORDER BY c.created_at DESC, c.id LIMIT ?2",
                unjudged("c")
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(
                params![labeller_id, scan.min(i64::MAX as usize) as i64, principal],
                claim_row,
            )
            .map_err(db)?,
        )
    }

    pub fn served_bands(&self, labeller_id: &str) -> Result<ServedBands> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT stream = 'control', difficulty_band, count(*) FROM review_items
                 WHERE labeller_id = ?1 AND difficulty_band IS NOT NULL GROUP BY 1, 2",
            )
            .map_err(db)?;
        let rows = stmt
            .query_map([labeller_id], |r| {
                Ok((
                    r.get::<_, i64>(0)? != 0,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(db)?;
        let mut served = ServedBands::default();
        for row in rows {
            let (control, band, n) = row.map_err(db)?;
            let Some(k) = usize::try_from(band).ok().filter(|k| *k < BANDS) else {
                continue;
            };
            let slot = if control {
                &mut served.controls
            } else {
                &mut served.real
            };
            slot[k] += n.max(0) as u64;
        }
        Ok(served)
    }

    pub fn insert_review_item(&self, item: &ReviewItemRow) -> Result<bool> {
        let changed = self
            .write()
            .execute(
                "INSERT INTO review_items (id, labeller_id, claim_id, stream, control_kind, control_truth, shown,
                 served_at, difficulty_band)
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9
                 WHERE NOT EXISTS (SELECT 1 FROM review_items WHERE labeller_id = ?2 AND answered_at IS NULL)",
                params![
                    item.id,
                    item.labeller_id,
                    item.claim_id,
                    item.stream.as_str(),
                    item.control_kind,
                    item.control_truth,
                    to_json(&item.shown),
                    item.served_at,
                    item.difficulty_band.map(i64::from)
                ],
            )
            .map_err(db)?;
        Ok(changed == 1)
    }

    pub fn answer_review_item(
        &self,
        item_id: &str,
        judgement: &Judgement,
        outcome: Option<&str>,
    ) -> Result<bool> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let changed = tx
            .execute(
                "UPDATE review_items SET answered_at = ?2, outcome = ?3 WHERE id = ?1 AND answered_at IS NULL",
                params![item_id, judgement.created_at, outcome],
            )
            .map_err(db)?;
        if changed != 1 {
            return Ok(false);
        }
        tx.execute(
            "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, reason, span,
             seconds, shown, consent, consent_at, licence, created_at, item_id, evidence_shown)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                judgement.id,
                judgement.claim_id,
                judgement.labeller_id,
                judgement.label.as_str(),
                judgement.label_type.as_str(),
                judgement.review_mode.as_str(),
                judgement.stream.as_str(),
                judgement.reason,
                judgement.span.as_ref().map(to_json),
                judgement.seconds,
                to_json(&judgement.shown),
                judgement.consent.as_str(),
                judgement.consent_at,
                judgement.licence,
                judgement.created_at,
                judgement.item_id,
                judgement.evidence_shown.map(|e| e.as_str())
            ],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(true)
    }

    pub fn judgement_for_item(&self, item_id: &str) -> Result<Option<Judgement>> {
        self.read()
            .query_row(
                &format!("{} WHERE item_id = ?1", crate::learning::JUDGEMENT_SELECT),
                [item_id],
                judgement_row,
            )
            .optional()
            .map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::learning::{ClaimDraft, ClaimEvidence, Label, ReviewMode};
    use crate::records::TraceRecord;
    use crate::sampling::Sampling;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, s)
    }

    fn seed(s: &Store, id: &str, verdict: &str, asker: Option<&str>) -> ClaimRecord {
        let trace: TraceRecord = serde_json::from_value(json!({
            "id": id, "collection_id": null, "index_id": null, "kind": "verify",
            "origin": "api", "query": "", "answer": null, "abstained": false,
            "confidence": null, "coverage": null, "top_score": null, "generator": null,
            "timings": lumen_core::events::StageTimings::default(), "hits": [],
            "sources": [], "claims": [], "abstain": null, "status": null,
            "shown_answer": null, "created_at": 1
        }))
        .unwrap();
        let mut claim = ClaimRecord::new(
            ClaimDraft {
                trace_id: id.into(),
                collection_id: None,
                sentence_index: 0,
                claim_text: "Values are dropped.".into(),
                evidence: vec![ClaimEvidence::new("d", None, 0, 5, "value")],
                verdict: verdict.into(),
                score: 0.5,
                scores: json!({}),
                model_id: "m".into(),
                backend: "b".into(),
                probability: 0.5,
                disagreement: false,
                created_at: 1,
            },
            &Sampling::default(),
        );
        claim.asker = asker.map(String::from);
        s.insert_trace_with_claims(&trace, std::slice::from_ref(&claim))
            .unwrap();
        claim
    }

    #[test]
    fn a_principal_has_one_labeller_and_is_found_only_once_it_exists() {
        let (_dir, s) = store();
        assert!(s.labeller_by_principal("key:a").unwrap().is_none());
        let first = s.labeller_for_principal("key:a").unwrap();
        let again = s.labeller_for_principal("key:a").unwrap();
        assert_eq!(first, again);
        assert_ne!(first.id, s.labeller_for_principal("key:b").unwrap().id);
        assert_eq!(s.labeller_by_principal("key:a").unwrap(), Some(first));
    }

    #[test]
    fn a_shadow_flip_outside_the_scan_window_is_still_offered_first() {
        use crate::shadow::{ShadowOutcome, ShadowScore};

        let (_dir, s) = store();
        let labeller = s.labeller_for_principal("key:a").unwrap();
        let mut claims: Vec<ClaimRecord> = ["a", "b", "c"]
            .iter()
            .map(|id| seed(&s, id, "supported", None))
            .collect();
        claims.sort_by(|x, y| x.id.cmp(&y.id));
        let last = claims.last().unwrap().id.clone();
        let first = |s: &Store| s.review_candidates(&labeller.id, 1).unwrap();
        assert_ne!(first(&s)[0].claim.id, last);
        let artefact = s.set_shadow("cand", "abc", "b", None, 2).unwrap();
        let flip = ShadowScore {
            claim_id: last.clone(),
            outcome: Some(ShadowOutcome {
                champion_score: 0.9,
                candidate_score: 0.1,
                champion_supported: true,
                candidate_supported: false,
            }),
        };
        s.record_shadow(&artefact, &[flip], 3).unwrap();
        let offered = first(&s);
        assert_eq!(
            (offered[0].claim.id.as_str(), offered[0].flip),
            (last.as_str(), true)
        );
        s.clear_shadow(4).unwrap();
        assert!(!first(&s)[0].flip);
    }

    #[test]
    fn settings_are_kept_and_overwritten() {
        let (_dir, s) = store();
        assert_eq!(s.setting("k").unwrap(), None);
        s.set_setting("k", "1").unwrap();
        s.set_setting("k", "2").unwrap();
        assert_eq!(s.setting("k").unwrap().as_deref(), Some("2"));
    }

    #[test]
    fn a_setting_changed_by_someone_else_is_not_replaced() {
        let (_dir, s) = store();
        assert_eq!(s.agree_on_setting("k", None, "1").unwrap(), "1");
        assert_eq!(s.agree_on_setting("k", None, "2").unwrap(), "1");
        assert_eq!(s.agree_on_setting("k", Some("0"), "2").unwrap(), "1");
        assert_eq!(s.agree_on_setting("k", Some("1"), "2").unwrap(), "2");
    }

    #[test]
    fn a_reviewer_holds_one_open_item_and_answers_it_once() {
        let (_dir, s) = store();
        let claim = seed(&s, "t", "supported", None);
        let other = seed(&s, "u", "supported", None);
        let labeller = s.labeller_for_principal("key:a").unwrap();
        let item = ReviewItemRow::new(
            &labeller.id,
            &claim.id,
            LabelStream::Audit,
            json!({ "x": 1 }),
        );
        assert!(s.insert_review_item(&item).unwrap());
        let second = ReviewItemRow::new(&labeller.id, &other.id, LabelStream::Audit, json!({}));
        assert!(!s.insert_review_item(&second).unwrap());
        assert_eq!(
            s.open_review_item(&labeller.id).unwrap().unwrap().id,
            item.id
        );

        let mut judgement = Judgement::new(
            &claim.id,
            &labeller.id,
            Label::Supported,
            ReviewMode::Blind,
            LabelStream::Audit,
            item.shown.clone(),
        );
        judgement.item_id = Some(item.id.clone());
        assert!(
            s.answer_review_item(&item.id, &judgement, Some("correct"))
                .unwrap()
        );
        assert!(!s.answer_review_item(&item.id, &judgement, None).unwrap());
        assert_eq!(s.judgements_for_claim(&claim.id).unwrap().len(), 1);
        assert_eq!(
            s.judgement_for_item(&item.id).unwrap().unwrap().id,
            judgement.id
        );
        let stored = s.review_item(&item.id).unwrap().unwrap();
        assert!(stored.answered_at.is_some());
        assert_eq!(stored.outcome.as_deref(), Some("correct"));
        assert_eq!(s.review_answered_since(&labeller.id, 0).unwrap(), 1);
        assert_eq!(s.review_served(&labeller.id).unwrap(), 1);
        assert!(s.open_review_item(&labeller.id).unwrap().is_none());
        assert!(s.insert_review_item(&second).unwrap());
    }

    #[test]
    fn candidates_leave_out_what_the_reviewer_already_judged_or_was_served() {
        let (_dir, s) = store();
        let a = seed(&s, "a", "supported", None);
        let b = seed(&s, "b", "supported", None);
        let c = seed(&s, "c", "unsupported", None);
        let me = s.labeller_for_principal("key:me").unwrap();
        let ids = |s: &Store| -> Vec<String> {
            let mut v: Vec<String> = s
                .review_candidates(&me.id, 100)
                .unwrap()
                .into_iter()
                .map(|c| c.claim.id)
                .collect();
            v.sort();
            v
        };
        let mut all = vec![a.id.clone(), b.id.clone(), c.id.clone()];
        all.sort();
        assert_eq!(ids(&s), all);
        s.insert_judgement(&Judgement::new(
            &a.id,
            &me.id,
            Label::Supported,
            ReviewMode::Inline,
            LabelStream::Nominated,
            json!({}),
        ))
        .unwrap();
        s.insert_review_item(&ReviewItemRow::new(
            &me.id,
            &b.id,
            LabelStream::Audit,
            json!({}),
        ))
        .unwrap();
        assert_eq!(ids(&s), vec![c.id.clone()]);
    }

    #[test]
    fn nomination_and_blind_counts_come_with_each_candidate() {
        let (_dir, s) = store();
        let a = seed(&s, "a", "supported", None);
        let other = s.labeller_for_principal("key:other").unwrap();
        let me = s.labeller_for_principal("key:me").unwrap();
        let before = s.review_candidates(&me.id, 10).unwrap();
        assert!(!before[0].nominated);
        assert_eq!(before[0].blind_labels, 0);
        s.insert_judgement(&Judgement::new(
            &a.id,
            &other.id,
            Label::Unsupported,
            ReviewMode::Inline,
            LabelStream::Nominated,
            json!({}),
        ))
        .unwrap();
        s.insert_judgement(&Judgement::new(
            &a.id,
            &other.id,
            Label::Supported,
            ReviewMode::Blind,
            LabelStream::Audit,
            json!({}),
        ))
        .unwrap();
        let after = s.review_candidates(&me.id, 10).unwrap();
        assert!(after[0].nominated);
        assert_eq!(after[0].blind_labels, 1);
    }

    #[test]
    fn control_bases_are_supported_claims_the_reviewer_did_not_ask() {
        let (_dir, s) = store();
        seed(&s, "mine", "supported", Some("key:me"));
        let theirs = seed(&s, "theirs", "supported", Some("key:other"));
        let unknown = seed(&s, "unknown", "supported", None);
        seed(&s, "bad", "unsupported", None);
        let me = s.labeller_for_principal("key:me").unwrap();
        let mut bases: Vec<String> = s
            .control_bases(&me.id, Some("key:me"), 100)
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        bases.sort();
        let mut want = vec![theirs.id, unknown.id];
        want.sort();
        assert_eq!(bases, want);
        assert_eq!(s.control_bases(&me.id, None, 100).unwrap().len(), 3);
    }

    #[test]
    fn judged_claim_texts_list_what_the_reviewer_already_labelled() {
        let (_dir, s) = store();
        let a = seed(&s, "a", "supported", None);
        seed(&s, "b", "supported", None);
        let me = s.labeller_for_principal("key:me").unwrap();
        assert!(s.judged_claim_texts(&me.id).unwrap().is_empty());
        s.insert_judgement(&Judgement::new(
            &a.id,
            &me.id,
            Label::Supported,
            ReviewMode::Inline,
            LabelStream::Nominated,
            json!({}),
        ))
        .unwrap();
        assert_eq!(s.judged_claim_texts(&me.id).unwrap(), vec![a.claim_text]);
    }

    #[test]
    fn a_dispute_only_ever_raises_the_active_probability() {
        let (_dir, s) = store();
        let a = seed(&s, "a", "supported", None);
        s.raise_active_probability(&a.id, 0.5).unwrap();
        assert_eq!(s.claim(&a.id).unwrap().unwrap().active_p, 0.5);
        s.raise_active_probability(&a.id, 0.1).unwrap();
        assert_eq!(s.claim(&a.id).unwrap().unwrap().active_p, 0.5);
    }
}
