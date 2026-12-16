use lumen_core::Result;
use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

use crate::learning::{Consent, Label, list};
use crate::meta::{Store, collect, db, to_json};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShareConsent {
    pub claim_id: String,
    pub labeller_id: String,
    pub content_hash: String,
    pub redactions: Vec<String>,
    pub licence: String,
    pub consented_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShareRecord {
    pub record_id: String,
    pub claim_id: String,
    pub package_id: String,
    pub licence: String,
    pub packaged_at: i64,
    pub withdraw_requested_at: Option<i64>,
    pub withdrawal_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShareTrusted {
    pub claim_id: String,
    pub supported: bool,
    pub posterior: f64,
    pub trusted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShareVote {
    pub labeller_id: String,
    pub principal: Option<String>,
    pub label: Label,
    pub reliability: Option<(f64, f64)>,
}

fn consent_row(r: &Row) -> rusqlite::Result<ShareConsent> {
    Ok(ShareConsent {
        claim_id: r.get(0)?,
        labeller_id: r.get(1)?,
        content_hash: r.get(2)?,
        redactions: list(r, 3)?,
        licence: r.get(4)?,
        consented_at: r.get(5)?,
    })
}

fn record_row(r: &Row) -> rusqlite::Result<ShareRecord> {
    Ok(ShareRecord {
        record_id: r.get(0)?,
        claim_id: r.get(1)?,
        package_id: r.get(2)?,
        licence: r.get(3)?,
        packaged_at: r.get(4)?,
        withdraw_requested_at: r.get(5)?,
        withdrawal_id: r.get(6)?,
    })
}

const RECORD_SELECT: &str = "SELECT record_id, claim_id, package_id, licence, packaged_at, withdraw_requested_at, withdrawal_id
     FROM share_ledger";

impl Store {
    pub fn share_trusted(&self) -> Result<Vec<ShareTrusted>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT claim_id, supported, posterior FROM claim_labels
                 WHERE status = 'trusted' AND supported IS NOT NULL ORDER BY claim_id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([], |r| {
                Ok(ShareTrusted {
                    claim_id: r.get(0)?,
                    supported: r.get::<_, i64>(1)? != 0,
                    posterior: r.get(2)?,
                    trusted: true,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn share_labelled_claim(&self, claim_id: &str) -> Result<Option<ShareTrusted>> {
        self.read()
            .query_row(
                "SELECT claim_id, supported, posterior, status = 'trusted' FROM claim_labels
                 WHERE claim_id = ?1 AND supported IS NOT NULL",
                [claim_id],
                |r| {
                    Ok(ShareTrusted {
                        claim_id: r.get(0)?,
                        supported: r.get::<_, i64>(1)? != 0,
                        posterior: r.get(2)?,
                        trusted: r.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(db)
    }

    pub fn share_consented_claims(&self) -> Result<Vec<String>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT DISTINCT claim_id FROM share_consents ORDER BY claim_id")
            .map_err(db)?;
        collect(stmt.query_map([], |r| r.get(0)).map_err(db)?)
    }

    pub fn share_votes(&self, claim_id: &str) -> Result<Vec<ShareVote>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT j.labeller_id, l.principal, j.label, r.sensitivity_lo, r.specificity_lo, r.weighted
                 FROM judgements j JOIN labellers l ON l.id = j.labeller_id
                 LEFT JOIN labeller_reliability r ON r.labeller_id = j.labeller_id
                 WHERE j.claim_id = ?1 AND j.label_type = 'human' AND j.review_mode IN ('blind', 'adjudication')
                 ORDER BY j.created_at, j.id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([claim_id], |r| {
                let weighted: Option<bool> = r.get(5)?;
                Ok(ShareVote {
                    labeller_id: r.get(0)?,
                    principal: r.get(1)?,
                    label: Label::read(r, 2)?,
                    reliability: match weighted {
                        Some(true) => Some((r.get(3)?, r.get(4)?)),
                        _ => None,
                    },
                })
            })
            .map_err(db)?,
        )
    }

    pub fn share_consents(&self, claim_id: &str) -> Result<Vec<ShareConsent>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT claim_id, labeller_id, content_hash, redactions, licence, consented_at
                 FROM share_consents WHERE claim_id = ?1 ORDER BY consented_at, labeller_id",
            )
            .map_err(db)?;
        collect(stmt.query_map([claim_id], consent_row).map_err(db)?)
    }

    pub fn give_share_consent(&self, consent: &ShareConsent) -> Result<()> {
        let conn = self.write();
        let tx = conn.unchecked_transaction().map_err(db)?;
        tx.execute(
            "INSERT INTO share_consents (claim_id, labeller_id, content_hash, redactions, licence, consented_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (claim_id, labeller_id) DO UPDATE SET content_hash = excluded.content_hash,
                 redactions = excluded.redactions, licence = excluded.licence, consented_at = excluded.consented_at",
            params![
                consent.claim_id,
                consent.labeller_id,
                consent.content_hash,
                to_json(&consent.redactions),
                consent.licence,
                consent.consented_at
            ],
        )
        .map_err(db)?;
        tx.execute(
            "UPDATE judgements SET consent = ?3, consent_at = ?4, licence = ?5
             WHERE claim_id = ?1 AND labeller_id = ?2 AND label_type = 'human'",
            params![
                consent.claim_id,
                consent.labeller_id,
                Consent::Share.as_str(),
                consent.consented_at,
                consent.licence
            ],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn withdraw_share_consent(
        &self,
        claim_id: &str,
        labeller_id: Option<&str>,
        at: i64,
    ) -> Result<usize> {
        let conn = self.write();
        let tx = conn.unchecked_transaction().map_err(db)?;
        let removed = tx
            .execute(
                "DELETE FROM share_consents WHERE claim_id = ?1 AND (?2 IS NULL OR labeller_id = ?2)",
                params![claim_id, labeller_id],
            )
            .map_err(db)?;
        tx.execute(
            "UPDATE judgements SET consent = ?3, consent_at = NULL, licence = NULL
             WHERE claim_id = ?1 AND (?2 IS NULL OR labeller_id = ?2)",
            params![claim_id, labeller_id, Consent::Local.as_str()],
        )
        .map_err(db)?;
        let pending = tx
            .execute(
                "UPDATE share_ledger SET withdraw_requested_at = ?2
                 WHERE claim_id = ?1 AND withdraw_requested_at IS NULL",
                params![claim_id, at],
            )
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(removed.max(pending))
    }

    pub fn withdraw_share_record(&self, record_id: &str, at: i64) -> Result<bool> {
        let changed = self
            .write()
            .execute(
                "UPDATE share_ledger SET withdraw_requested_at = coalesce(withdraw_requested_at, ?2)
                 WHERE record_id = ?1",
                params![record_id, at],
            )
            .map_err(db)?;
        Ok(changed > 0)
    }

    pub fn record_shared(&self, records: &[ShareRecord]) -> Result<()> {
        let conn = self.write();
        let tx = conn.unchecked_transaction().map_err(db)?;
        for r in records {
            tx.execute(
                "INSERT INTO share_ledger (record_id, claim_id, package_id, licence, packaged_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    r.record_id,
                    r.claim_id,
                    r.package_id,
                    r.licence,
                    r.packaged_at
                ],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    pub fn share_ledger(&self) -> Result<Vec<ShareRecord>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!("{RECORD_SELECT} ORDER BY packaged_at, record_id"))
            .map_err(db)?;
        collect(stmt.query_map([], record_row).map_err(db)?)
    }

    pub fn share_ledger_of(&self, claim_id: &str) -> Result<Vec<ShareRecord>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{RECORD_SELECT} WHERE claim_id = ?1 ORDER BY packaged_at, record_id"
            ))
            .map_err(db)?;
        collect(stmt.query_map([claim_id], record_row).map_err(db)?)
    }

    pub fn share_reviewed(&self, labeller_id: &str) -> Result<Vec<String>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT claim_id FROM judgements
                 WHERE labeller_id = ?1 AND label_type = 'human' AND review_mode IN ('blind', 'adjudication')
                 ORDER BY claim_id",
            )
            .map_err(db)?;
        collect(stmt.query_map([labeller_id], |r| r.get(0)).map_err(db)?)
    }

    pub fn claim_generators(&self) -> Result<Vec<(Option<String>, String, i64)>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT t.generator, t.origin, count(*) FROM claims c JOIN traces t ON t.id = c.trace_id
                 GROUP BY t.generator, t.origin ORDER BY t.generator, t.origin",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(db)?,
        )
    }

    pub fn mark_withdrawn(&self, record_ids: &[String], withdrawal_id: &str) -> Result<()> {
        let conn = self.write();
        let tx = conn.unchecked_transaction().map_err(db)?;
        for id in record_ids {
            tx.execute(
                "UPDATE share_ledger SET withdrawal_id = ?2 WHERE record_id = ?1",
                params![id, withdrawal_id],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)
    }
}
