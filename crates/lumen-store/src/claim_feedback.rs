use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, params};

use crate::Store;
use crate::learning::{NOMINATED, Signal, claim_id};
use crate::meta::db;
use crate::sampling::{Priority, Sampling};

pub const APP_CONFIRM: &str = "app_confirm";
pub const APP_DISPUTE: &str = "app_dispute";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimRef {
    Id(String),
    Index(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimVerdict {
    Confirm,
    Dispute,
}

impl ClaimVerdict {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "confirm" => Some(Self::Confirm),
            "dispute" => Some(Self::Dispute),
            _ => None,
        }
    }

    pub fn kind(self) -> &'static str {
        match self {
            Self::Confirm => APP_CONFIRM,
            Self::Dispute => APP_DISPUTE,
        }
    }
}

fn insert_signal_row(conn: &Connection, s: &Signal, by_viewer: bool) -> Result<()> {
    conn.execute(
        "INSERT INTO signals (id, trace_id, claim_id, kind, created_at, by_viewer)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (id) DO UPDATE SET by_viewer = coalesce(min(by_viewer, excluded.by_viewer), excluded.by_viewer)",
        params![
            s.id,
            s.trace_id,
            s.claim_id,
            s.kind,
            s.created_at,
            by_viewer
        ],
    )
    .map_err(db)?;
    Ok(())
}

fn signal_id(kind: &str, claim: &str) -> String {
    blake3::hash(format!("{kind}\0{claim}").as_bytes())
        .to_hex()
        .to_string()
}

impl Store {
    pub fn claim_feedback(
        &self,
        trace_id: &str,
        claim: &ClaimRef,
        verdict: ClaimVerdict,
        sampling: &Sampling,
        by_viewer: bool,
    ) -> Result<Signal> {
        let id = match claim {
            ClaimRef::Id(id) => id.clone(),
            ClaimRef::Index(index) => claim_id(trace_id, *index),
        };
        let record = self
            .claim(&id)?
            .filter(|c| c.trace_id == trace_id)
            .ok_or_else(|| Error::NotFound(format!("claim '{id}' of trace '{trace_id}'")))?;
        let signal = Signal {
            id: signal_id(verdict.kind(), &record.id),
            trace_id: trace_id.into(),
            claim_id: Some(record.id.clone()),
            chunk_id: None,
            kind: verdict.kind().into(),
            position: None,
            explored: false,
            created_at: now_ms(),
        };
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        insert_signal_row(&tx, &signal, by_viewer)?;
        if verdict == ClaimVerdict::Dispute {
            let nominated = Signal {
                id: signal_id(NOMINATED, &record.id),
                kind: NOMINATED.into(),
                ..signal.clone()
            };
            insert_signal_row(&tx, &nominated, by_viewer)?;
            let priority = &record.scores["priority"];
            let p = sampling.active_probability(&Priority {
                disagreement: priority["disagreement"].as_bool().unwrap_or(false),
                uncertainty: priority["uncertainty"].as_f64().unwrap_or(0.0),
                dispute: true,
                feedback: true,
            });
            tx.execute(
                "UPDATE claims SET active_p = max(active_p, ?2) WHERE id = ?1",
                params![record.id, p],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)?;
        Ok(signal)
    }
}
