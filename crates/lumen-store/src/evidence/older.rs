use std::ops::ControlFlow;

use lumen_core::Result;
use rusqlite::params;

use super::links::{LinkedClaim, find_places, link_claims};
use crate::learning::{CLAIM_SQL, ClaimRecord, claim_row};
use crate::meta::{Store, collect, db, readable};

pub const OLDER_ANSWERS: usize = 1_000;
const IN_ONE_WRITE: usize = 20;
const LINKED_UP_TO: &str = "evidence_linked_up_to";

impl Store {
    pub fn link_older_answers(&self) -> Result<ControlFlow<()>> {
        let after = self.setting(LINKED_UP_TO)?.unwrap_or_default();
        let ids = self.answers_after(&after)?;
        for group in ids.chunks(IN_ONE_WRITE) {
            let mut claims = Vec::new();
            for id in group {
                claims.extend(self.older_answer(id)?);
            }
            self.link_group(&claims, group.last().map_or("", String::as_str))?;
        }
        Ok(if ids.len() < OLDER_ANSWERS {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        })
    }

    fn answers_after(&self, id: &str) -> Result<Vec<String>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT id FROM traces WHERE id > ?1 ORDER BY id LIMIT ?2")
            .map_err(db)?;
        collect(
            stmt.query_map(params![id, OLDER_ANSWERS as i64], |r| r.get(0))
                .map_err(db)?,
        )
    }

    fn older_answer(&self, id: &str) -> Result<Vec<LinkedClaim>> {
        let claims = self.readable_claims(id)?;
        if claims.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.read();
        let shown: Option<String> = readable(conn.query_row(
            "SELECT claims FROM traces WHERE id = ?1",
            [id],
            |r| r.get(0),
        ))?;
        let Some(shown) = shown else {
            return Ok(Vec::new());
        };
        match serde_json::from_str::<Vec<_>>(&shown) {
            Ok(shown) => find_places(&conn, &shown, &claims),
            Err(error) => {
                tracing::warn!(answer = id, %error, "an older answer stays without links");
                Ok(Vec::new())
            }
        }
    }

    fn readable_claims(&self, answer: &str) -> Result<Vec<ClaimRecord>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{CLAIM_SQL} WHERE trace_id = ?1 ORDER BY sentence_index"
            ))
            .map_err(db)?;
        stmt.query_map([answer], claim_row)
            .map_err(db)?
            .filter_map(|row| readable(row).transpose())
            .collect()
    }

    fn link_group(&self, claims: &[LinkedClaim], last: &str) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        link_claims(&tx, claims)?;
        tx.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = max(value, excluded.value)",
            params![LINKED_UP_TO, last],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }
}

#[cfg(test)]
mod tests;
