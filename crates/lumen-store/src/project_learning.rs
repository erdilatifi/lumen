use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, Row, params};

use crate::meta::{collect, db};
use crate::workspace::{need_open_project, need_project};
use crate::{Store, new_id};

pub fn project_scope(project: &str) -> String {
    format!("project:{project}")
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    let action = match r.get::<_, String>(2)?.as_str() {
        "undone" => PromotionAction::Undone,
        _ => PromotionAction::Promoted,
    };
    Ok(Promotion {
        id: r.get(0)?,
        artefact_id: r.get(1)?,
        action,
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
