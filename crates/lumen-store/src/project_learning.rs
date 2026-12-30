use std::collections::BTreeMap;

use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, Row, params};
use serde::Serialize;
use utoipa::ToSchema;

use crate::meta::{collect, db, to_json};
use crate::project_learned::{
    IgnoredPeriod, ignored_in, inside_ignored, learning_off, still_learning,
};
use crate::workspace::{need_open_project, need_project};
use crate::{Store, new_id};

pub(crate) const SIGNALS_EVENT: &str = "project_signals";
pub const PROJECT_SIGNAL_LIMIT: usize = 500;

pub fn project_scope(project: &str) -> String {
    format!("project:{project}")
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct ProjectSignals {
    pub signals: usize,
    pub more: bool,
    pub strong: usize,
    pub medium: usize,
    pub weak: usize,
    pub kinds: BTreeMap<String, usize>,
    pub latest: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalsReading {
    pub signals: ProjectSignals,
    ignored: Vec<IgnoredPeriod>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strength {
    Strong,
    Medium,
    Weak,
}

impl Strength {
    fn of(kind: &str) -> Self {
        match kind {
            "open_source" | "copy_span" => Self::Weak,
            "version_restored" => Self::Medium,
            _ => Self::Strong,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LearningSignal {
    pub kind: String,
    pub strength: Strength,
    pub subject_id: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PromotionAction {
    Promoted,
    Undone,
}

impl PromotionAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Promoted => "promoted",
            Self::Undone => "undone",
        }
    }

    pub(crate) fn parse(text: &str) -> Self {
        match text {
            "undone" => Self::Undone,
            _ => Self::Promoted,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewPromotion {
    pub artefact_id: String,
    pub action: PromotionAction,
    pub score_before: f64,
    pub score_after: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Promotion {
    pub id: String,
    pub artefact_id: String,
    pub action: PromotionAction,
    pub score_before: f64,
    pub score_after: f64,
    pub created_by: String,
    pub created_at: i64,
}

fn signal_row(r: &Row) -> rusqlite::Result<LearningSignal> {
    let kind: String = r.get(0)?;
    Ok(LearningSignal {
        strength: Strength::of(&kind),
        kind,
        subject_id: r.get(1)?,
        created_at: r.get(2)?,
    })
}

fn promotion_row(r: &Row) -> rusqlite::Result<Promotion> {
    Ok(Promotion {
        id: r.get(0)?,
        artefact_id: r.get(1)?,
        action: PromotionAction::parse(&r.get::<_, String>(2)?),
        score_before: r.get(3)?,
        score_after: r.get(4)?,
        created_by: r.get(5)?,
        created_at: r.get(6)?,
    })
}

pub(crate) fn insert_promotion(
    conn: &Connection,
    workspace: &str,
    project: &str,
    new: &NewPromotion,
    created_by: &str,
) -> Result<String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO learning_promotions (id, workspace_id, project_id, artefact_id, action,
         score_before, score_after, created_by, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
        params![
            id,
            workspace,
            project,
            new.artefact_id,
            new.action.as_str(),
            new.score_before,
            new.score_after,
            created_by,
            now_ms()
        ],
    )
    .map_err(db)?;
    Ok(id)
}

impl Store {
    pub fn learning_signals(&self, workspace: &str, project: &str) -> Result<Vec<LearningSignal>> {
        let conn = self.read();
        need_project(&conn, workspace, project)?;
        let mut stmt = conn
            .prepare(
                "SELECT kind, subject_id, created_at FROM learning_signals
                 WHERE workspace_id = ?1 AND project_id = ?2 ORDER BY created_at, kind, subject_id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([workspace, project], signal_row)
                .map_err(db)?,
        )
    }

    pub fn projects_to_look_at(&self, limit: usize) -> Result<Vec<(String, String)>> {
        let conn = self.read();
        let off = learning_off("'project:' || p.id");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT p.workspace_id, p.id FROM projects p
                 LEFT JOIN learn_events e ON e.scope = 'project:' || p.id AND e.kind = ?1
                 WHERE p.deleted_at IS NULL AND p.status = 'active' AND NOT {off}
                 ORDER BY e.created_at, p.id LIMIT ?2"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(params![SIGNALS_EVENT, limit as i64], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(db)?,
        )
    }

    pub fn project_signals(&self, workspace: &str, project: &str) -> Result<ProjectSignals> {
        let conn = self.read();
        let ignored = inside_ignored("?4", "s.created_at");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT kind, subject_id, created_at FROM learning_signals s
                 WHERE workspace_id = ?1 AND project_id = ?2 AND NOT {ignored}
                 ORDER BY created_at DESC, kind, subject_id LIMIT ?3"
            ))
            .map_err(db)?;
        let mut read: Vec<LearningSignal> = collect(
            stmt.query_map(
                params![
                    workspace,
                    project,
                    PROJECT_SIGNAL_LIMIT as i64 + 1,
                    project_scope(project)
                ],
                signal_row,
            )
            .map_err(db)?,
        )?;
        let more = read.len() > PROJECT_SIGNAL_LIMIT;
        read.truncate(PROJECT_SIGNAL_LIMIT);
        let mut found = ProjectSignals {
            signals: read.len(),
            more,
            latest: read.first().map(|s| s.created_at),
            ..ProjectSignals::default()
        };
        for signal in read {
            match signal.strength {
                Strength::Strong => found.strong += 1,
                Strength::Medium => found.medium += 1,
                Strength::Weak => found.weak += 1,
            }
            *found.kinds.entry(signal.kind).or_default() += 1;
        }
        Ok(found)
    }

    pub fn read_project_signals(&self, workspace: &str, project: &str) -> Result<SignalsReading> {
        let ignored = ignored_in(&self.read(), project)?;
        Ok(SignalsReading {
            signals: self.project_signals(workspace, project)?,
            ignored,
        })
    }

    pub fn keep_project_signals(
        &self,
        workspace: &str,
        project: &str,
        reading: &SignalsReading,
        now: i64,
    ) -> Result<bool> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        if !still_learning(&tx, project, &reading.ignored)? {
            return Ok(false);
        }
        let kept = tx
            .execute(
                "INSERT OR REPLACE INTO learn_events (id, scope, kind, detail, created_at)
                 SELECT ?3 || ':' || id, ?4, ?3, ?5, ?6 FROM projects
                 WHERE workspace_id = ?1 AND id = ?2 AND deleted_at IS NULL AND status = 'active'",
                params![
                    workspace,
                    project,
                    SIGNALS_EVENT,
                    project_scope(project),
                    to_json(&reading.signals),
                    now
                ],
            )
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(kept == 1)
    }

    pub fn record_promotion(
        &self,
        workspace: &str,
        project: &str,
        new: &NewPromotion,
        created_by: &str,
    ) -> Result<String> {
        if !new.score_before.is_finite() || !new.score_after.is_finite() {
            return Err(Error::Invalid("a score must be a number".into()));
        }
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need_open_project(&tx, workspace, project)?;
        let id = insert_promotion(&tx, workspace, project, new, created_by)?;
        tx.commit().map_err(db)?;
        Ok(id)
    }

    pub fn promotions(&self, workspace: &str, project: &str) -> Result<Vec<Promotion>> {
        let conn = self.read();
        need_project(&conn, workspace, project)?;
        let mut stmt = conn
            .prepare(
                "SELECT id, artefact_id, action, score_before, score_after, created_by, created_at
                 FROM learning_promotions WHERE workspace_id = ?1 AND project_id = ?2
                 ORDER BY created_at, id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([workspace, project], promotion_row)
                .map_err(db)?,
        )
    }
}

#[cfg(test)]
#[path = "project_learning/tests.rs"]
mod tests;
