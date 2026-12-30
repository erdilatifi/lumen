use std::collections::{BTreeMap, HashSet};

use lumen_core::Result;
use lumen_stats::rerank::FEATURES;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};
use utoipa::ToSchema;

use crate::meta::{collect, db, to_json};
use crate::project_learning::{ProjectSignals, PromotionAction, SIGNALS_EVENT, project_scope};
use crate::project_ranking::{BY_LEARNING, WORSE_EVENT, champion_in, drop_ranking};
use crate::rerank::{RERANKER_SHADOW, USES, weights_of};
use crate::workspace::{ProjectStatus, need_project};
use crate::{Store, new_id};

pub(crate) const IGNORED_EVENT: &str = "learning_ignored";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IgnoredPeriod {
    from: i64,
    until: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct LearnedTrial {
    pub order_id: String,
    pub since: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct LearnedChange {
    pub id: String,
    pub action: PromotionAction,
    pub order_id: String,
    pub by_lumen: bool,
    pub at: i64,
    #[schema(minimum = 0.0, maximum = 1.0)]
    pub score_before: f64,
    #[schema(minimum = 0.0, maximum = 1.0)]
    pub score_after: f64,
    pub comparisons: Option<u64>,
    pub weights: BTreeMap<String, f64>,
    pub can_undo: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct LearnedAlarm {
    pub at: i64,
    pub order_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct ProjectLearned {
    pub enabled: bool,
    pub signals: ProjectSignals,
    pub trial: Option<LearnedTrial>,
    pub alarm: Option<LearnedAlarm>,
    pub changes: Vec<LearnedChange>,
}

pub(crate) fn inside_ignored(scope: &str, at: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM learn_events i WHERE i.scope = {scope} AND i.kind = '{IGNORED_EVENT}'
         AND {at} BETWEEN i.created_at AND coalesce(json_extract(i.detail, '$.until'), {at}))"
    )
}

pub(crate) fn learning_off(scope: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM learn_events i WHERE i.scope = {scope} AND i.kind = '{IGNORED_EVENT}'
         AND json_extract(i.detail, '$.until') IS NULL)"
    )
}

pub(crate) fn enabled_in(conn: &Connection, project: &str) -> Result<bool> {
    let off = learning_off("?1");
    conn.query_row(
        &format!("SELECT NOT {off}"),
        [project_scope(project)],
        |r| r.get(0),
    )
    .map_err(db)
}

pub(crate) fn ignored_in(conn: &Connection, project: &str) -> Result<Vec<IgnoredPeriod>> {
    let mut stmt = conn
        .prepare(
            "SELECT created_at, json_extract(detail, '$.until') FROM learn_events
             WHERE scope = ?1 AND kind = ?2 ORDER BY created_at, id",
        )
        .map_err(db)?;
    collect(
        stmt.query_map(params![project_scope(project), IGNORED_EVENT], |r| {
            Ok(IgnoredPeriod {
                from: r.get(0)?,
                until: r.get(1)?,
            })
        })
        .map_err(db)?,
    )
}

pub(crate) fn still_learning(
    conn: &Connection,
    project: &str,
    seen: &[IgnoredPeriod],
) -> Result<bool> {
    Ok(enabled_in(conn, project)? && ignored_in(conn, project)? == seen)
}

fn ignore(conn: &Connection, project: &str, from: i64, until: Option<i64>) -> Result<()> {
    conn.execute(
        "INSERT INTO learn_events (id, scope, kind, detail, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            new_id(),
            project_scope(project),
            IGNORED_EVENT,
            to_json(&json!({ "until": until })),
            from
        ],
    )
    .map_err(db)?;
    Ok(())
}

fn change_row(r: &Row) -> rusqlite::Result<LearnedChange> {
    let gates: Option<Value> = r
        .get::<_, Option<String>>(6)?
        .and_then(|text| serde_json::from_str(&text).ok());
    let payload: Value = serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or(Value::Null);
    Ok(LearnedChange {
        id: r.get(0)?,
        order_id: r.get(1)?,
        action: PromotionAction::parse(&r.get::<_, String>(2)?),
        score_before: r.get(3)?,
        score_after: r.get(4)?,
        by_lumen: r.get::<_, String>(5)? == BY_LEARNING,
        comparisons: gates.and_then(|g| g["gates"]["train_pairs"].as_u64()),
        weights: weights_of(&payload)
            .map(|w| FEATURES.iter().map(|f| f.to_string()).zip(w).collect())
            .unwrap_or_default(),
        at: r.get(8)?,
        can_undo: false,
    })
}

impl Store {
    pub fn project_learned(&self, workspace: &str, project: &str) -> Result<ProjectLearned> {
        let signals = self.project_signals(workspace, project)?;
        let conn = self.read();
        let open = need_project(&conn, workspace, project)?.status == ProjectStatus::Active;
        let scope = project_scope(project);
        let mut stmt = conn
            .prepare(
                "SELECT p.id, p.artefact_id, p.action, p.score_before, p.score_after, p.created_by,
                 a.gate_report, a.payload, p.created_at
                 FROM learning_promotions p JOIN artefacts a ON a.id = p.artefact_id
                 WHERE p.workspace_id = ?1 AND p.project_id = ?2
                 ORDER BY p.created_at DESC, p.rowid DESC",
            )
            .map_err(db)?;
        let mut changes: Vec<LearnedChange> = collect(
            stmt.query_map([workspace, project], change_row)
                .map_err(db)?,
        )?;
        if let Some(champion) = champion_in(&conn, &scope)?
            && let Some(current) = changes
                .iter_mut()
                .find(|c| c.order_id == champion && c.action == PromotionAction::Promoted)
        {
            current.can_undo = open;
        }
        let trial = conn
            .query_row(
                "SELECT a.id, a.status_at FROM champions c JOIN artefacts a ON a.id = c.artefact_id
                 WHERE c.scope = ?1 AND c.kind = ?2",
                params![scope, RERANKER_SHADOW],
                |r| {
                    Ok(LearnedTrial {
                        order_id: r.get(0)?,
                        since: r.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(db)?;
        let alarm = conn
            .query_row(
                "SELECT created_at, json_extract(detail, '$.order') FROM learn_events
                 WHERE scope = ?1 AND kind = ?2 ORDER BY created_at DESC LIMIT 1",
                params![scope, WORSE_EVENT],
                |r| {
                    Ok(LearnedAlarm {
                        at: r.get(0)?,
                        order_id: r.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(db)?;
        Ok(ProjectLearned {
            enabled: enabled_in(&conn, project)?,
            signals,
            trial,
            alarm,
            changes,
        })
    }

    pub fn set_project_learning(
        &self,
        workspace: &str,
        project: &str,
        enabled: bool,
        now: i64,
    ) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need_project(&tx, workspace, project)?;
        if enabled {
            tx.execute(
                "UPDATE learn_events SET detail = json_set(detail, '$.until', ?3)
                 WHERE scope = ?1 AND kind = ?2 AND json_extract(detail, '$.until') IS NULL",
                params![project_scope(project), IGNORED_EVENT, now],
            )
            .map_err(db)?;
        } else if enabled_in(&tx, project)? {
            ignore(&tx, project, now, None)?;
        }
        tx.commit().map_err(db)
    }

    pub fn reset_project_learning(&self, workspace: &str, project: &str, now: i64) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need_project(&tx, workspace, project)?;
        let enabled = enabled_in(&tx, project)?;
        tx.execute(
            "DELETE FROM learning_promotions WHERE workspace_id = ?1 AND project_id = ?2",
            [workspace, project],
        )
        .map_err(db)?;
        drop_ranking(&tx, project)?;
        tx.execute(
            "DELETE FROM holdouts WHERE scope = ?1",
            [project_scope(project)],
        )
        .map_err(db)?;
        tx.execute(
            "DELETE FROM learn_events WHERE scope = ?1 AND kind IN (?2, ?3, ?4)",
            params![
                project_scope(project),
                IGNORED_EVENT,
                SIGNALS_EVENT,
                WORSE_EVENT
            ],
        )
        .map_err(db)?;
        ignore(&tx, project, 0, Some(now))?;
        if !enabled {
            ignore(&tx, project, now, None)?;
        }
        tx.commit().map_err(db)
    }

    pub(crate) fn ignored_periods(&self, project: &str) -> Result<Vec<IgnoredPeriod>> {
        ignored_in(&self.read(), project)
    }

    pub(crate) fn ignored_traces(&self, project: &str) -> Result<HashSet<String>> {
        let conn = self.read();
        let inside = inside_ignored("?1", "u.at");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT DISTINCT u.trace_id FROM
                 (SELECT id AS trace_id, created_at AS at FROM traces UNION ALL {USES}) u
                 WHERE {inside}"
            ))
            .map_err(db)?;
        let ids: Vec<String> = collect(
            stmt.query_map([project_scope(project)], |r| r.get(0))
                .map_err(db)?,
        )?;
        Ok(ids.into_iter().collect())
    }
}

#[cfg(test)]
#[path = "project_learned/tests.rs"]
mod tests;
