use std::ops::ControlFlow;

use lumen_core::Result;
use lumen_core::events::ClaimCheck;
use rusqlite::{OptionalExtension, params};

use super::links::link_answer;
use crate::learning::ClaimRecord;
use crate::meta::{Store, collect, db};

pub const OLDER_ANSWERS: usize = 1_000;
const IN_ONE_WRITE: usize = 20;
const LINKED_UP_TO: &str = "evidence_linked_up_to";

struct Older {
    shown: Vec<ClaimCheck>,
    claims: Vec<ClaimRecord>,
}

impl Store {
    pub fn link_older_answers(&self) -> Result<ControlFlow<()>> {
        let after = self.setting(LINKED_UP_TO)?.unwrap_or_default();
        let ids = self.answers_after(&after)?;
        for group in ids.chunks(IN_ONE_WRITE) {
            let answers = group
                .iter()
                .filter_map(|id| self.older(id).transpose())
                .collect::<Result<Vec<_>>>()?;
            self.link_group(&answers, group.last().map_or("", String::as_str))?;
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

    fn older(&self, id: &str) -> Result<Option<Older>> {
        let claims = self.claims_for_trace(id)?;
        if claims.is_empty() {
            return Ok(None);
        }
        let shown: Option<String> = self
            .read()
            .query_row("SELECT claims FROM traces WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db)?;
        let Some(shown) = shown else {
            return Ok(None);
        };
        match serde_json::from_str(&shown) {
            Ok(shown) => Ok(Some(Older { shown, claims })),
            Err(error) => {
                tracing::warn!(answer = id, %error, "an older answer stays without links");
                Ok(None)
            }
        }
    }

    fn link_group(&self, answers: &[Older], last: &str) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        for answer in answers {
            link_answer(&tx, &answer.shown, &answer.claims)?;
        }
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
