use std::collections::{BTreeMap, HashMap, HashSet};

use lumen_core::{Error, Result};
use lumen_stats::calibrate::{Labelled, Platt, venn_abers};
use lumen_stats::gate::{DEFAULT_QUERY_BUDGET, HOLDOUT_MIN, HOLDOUT_SHARE, NOISE_FLOOR};
use lumen_stats::recipe::{self, Champion, Data, Example, GateReport, Outcome};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;

use crate::learning::{claim_cut, hash, registry_cut};
use crate::meta::{Store, collect, db, to_json};
use crate::project_learned::{IgnoredPeriod, still_learning};
use crate::project_learning::project_scope;
use crate::project_ranking::roll_back_projects;
use crate::sampling::{Draw, drawn, unit};

mod display;
mod recipes;

pub use display::{
    DISPLAY, DISPLAY_LABELS, DisplayChecker, DisplayFit, DisplayStatus, Displayed, ReliabilityBin,
    displayed,
};
pub use recipes::{LoopRecipe, RECIPE, RECIPE_FORMAT, SHADOW_CLAIMS, SHADOW_DAYS, fixed_knobs};

pub const THRESHOLD: &str = "threshold";
pub const CALIBRATION: &str = "calibration";
pub const BOOST_DAYS: i64 = 30;
const DAY_MS: i64 = 86_400_000;
pub(crate) const DEPLOYMENT: &str = "deployment";
const UNLABELLED_LIMIT: i64 = 2000;

pub fn scope_of(collection: Option<&str>) -> String {
    collection.map_or_else(|| DEPLOYMENT.to_string(), |c| format!("collection:{c}"))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LearnSettings {
    pub noise: f64,
    pub eta: f64,
    pub alpha: f64,
    pub delta: f64,
    pub miss_upper: Option<f64>,
}

impl Default for LearnSettings {
    fn default() -> Self {
        Self {
            noise: NOISE_FLOOR,
            eta: recipe::DEFAULT_ETA,
            alpha: recipe::ALPHA,
            delta: recipe::DELTA,
            miss_upper: None,
        }
    }
}

impl LearnSettings {
    pub fn charge(&self) -> f64 {
        self.miss_upper.map_or(self.noise, |m| m.max(self.noise))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct StoredArtefact {
    pub id: String,
    pub kind: String,
    pub scope: String,
    pub parent_id: Option<String>,
    pub base_model: String,
    pub train_labels_hash: String,
    pub status: String,
    #[schema(value_type = Object)]
    pub payload: Value,
    #[schema(value_type = Option<Object>)]
    pub gate_report: Option<Value>,
    pub created_at: i64,
    pub status_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HoldoutRead {
    pub claims: Vec<String>,
    pub query: u32,
    pub seed: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LearnEvent {
    pub id: String,
    pub scope: String,
    pub kind: String,
    #[schema(value_type = Object)]
    pub detail: Value,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Interval {
    pub lower: f64,
    pub upper: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ScopeStatus {
    pub scope: String,
    pub global_cut: f64,
    pub cut: f64,
    pub certified_cut: f64,
    pub audit_labels: usize,
    pub holdout: usize,
    pub risk: Option<Interval>,
    pub probability_at_cut: Option<Interval>,
    pub boosted: bool,
    pub champions: Vec<StoredArtefact>,
    pub alarms: Vec<LearnEvent>,
    pub memory: Option<crate::MemoryGate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<DisplayStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct LearnStatus {
    pub alpha: f64,
    pub scopes: Vec<ScopeStatus>,
    pub consolidation: Option<LearnEvent>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LearnReport {
    pub scope: String,
    pub audit_labels: usize,
    pub cut: f64,
    pub certified_cut: f64,
    pub rolled_back: bool,
    pub promoted: Vec<String>,
    pub gates: Vec<Value>,
}

#[derive(Clone)]
struct AuditLabel {
    id: String,
    scope: String,
    example: Example,
    labelled_at: i64,
}

struct Champions {
    threshold: Option<StoredArtefact>,
    calibration: Option<StoredArtefact>,
    reverted_at: Option<i64>,
    reverted_cut: Option<f64>,
    boost_until: Option<i64>,
}

fn number(payload: Option<&StoredArtefact>, key: &str) -> Option<f64> {
    payload.and_then(|a| a.payload.get(key)?.as_f64())
}

fn gate_json(report: &GateReport) -> Value {
    json!({
        "kind": report.kind,
        "passed": report.passed,
        "holdout": report.holdout,
        "query": report.query,
        "gates": report.gates.iter().map(|g| json!({
            "name": g.name, "required": g.required, "passed": g.passed,
            "value": g.value, "bound": g.bound,
        })).collect::<Vec<_>>(),
    })
}

fn artefact_row(r: &rusqlite::Row) -> rusqlite::Result<StoredArtefact> {
    let payload: String = r.get(7)?;
    let report: Option<String> = r.get(8)?;
    Ok(StoredArtefact {
        id: r.get(0)?,
        kind: r.get(1)?,
        scope: r.get(2)?,
        parent_id: r.get(3)?,
        base_model: r.get(4)?,
        train_labels_hash: r.get(5)?,
        status: r.get(6)?,
        payload: serde_json::from_str(&payload).unwrap_or(Value::Null),
        gate_report: report.and_then(|t| serde_json::from_str(&t).ok()),
        created_at: r.get(9)?,
        status_at: r.get(10)?,
    })
}

const ARTEFACT_SELECT: &str =
    "SELECT a.id, a.kind, a.scope, a.parent_id, a.base_model, a.train_labels_hash,
    a.status, a.payload, a.gate_report, a.created_at, a.status_at FROM artefacts a";

#[derive(Debug, Clone)]
pub struct NewArtefact<'a> {
    pub kind: &'a str,
    pub scope: &'a str,
    pub base_model: &'a str,
    pub train_labels_hash: &'a str,
    pub payload: Value,
    pub gate_report: Option<Value>,
}

pub fn artefact_id(new: &NewArtefact) -> String {
    hash(
        format!(
            "{}\0{}\0{}\0{}\0{}",
            new.kind,
            new.scope,
            new.base_model,
            new.train_labels_hash,
            to_json(&new.payload)
        )
        .as_bytes(),
    )
}

pub(crate) fn promote_in(conn: &Connection, new: &NewArtefact, now: i64) -> Result<String> {
    let id = artefact_id(new);
    let parent: Option<String> = conn
        .query_row(
            "SELECT artefact_id FROM champions WHERE scope = ?1 AND kind = ?2",
            params![new.scope, new.kind],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?;
    conn.execute(
        "INSERT OR IGNORE INTO artefacts (id, kind, scope, parent_id, base_model, train_labels_hash, status,
         gate_report, path, created_at, status_at, payload) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'candidate', ?7, NULL, ?8, ?8, ?9)",
        params![
            id,
            new.kind,
            new.scope,
            parent.as_deref().filter(|p| *p != id),
            new.base_model,
            new.train_labels_hash,
            new.gate_report.as_ref().map(to_json),
            now,
            to_json(&new.payload)
        ],
    )
    .map_err(db)?;
    point_in(conn, new.scope, new.kind, &id, "retired", now)?;
    Ok(id)
}

pub(crate) fn all_kept<T: Serialize>(conn: &Connection, table: &str, ids: &[T]) -> Result<bool> {
    let kept: i64 = conn
        .query_row(
            &format!("SELECT count(*) FROM {table} WHERE id IN (SELECT value FROM json_each(?1))"),
            [to_json(&ids)],
            |r| r.get(0),
        )
        .map_err(db)?;
    Ok(kept as usize == ids.len())
}

pub(crate) fn point_in(
    conn: &Connection,
    scope: &str,
    kind: &str,
    id: &str,
    old_status: &str,
    now: i64,
) -> Result<()> {
    conn.execute(
        "UPDATE artefacts SET status = ?3, status_at = ?4
         WHERE scope = ?1 AND kind = ?2 AND status = 'champion'",
        params![scope, kind, old_status, now],
    )
    .map_err(db)?;
    let changed = conn
        .execute(
            "UPDATE artefacts SET status = 'champion', status_at = ?4
             WHERE id = ?3 AND scope = ?1 AND kind = ?2",
            params![scope, kind, id, now],
        )
        .map_err(db)?;
    if changed != 1 {
        return Err(Error::Storage(format!(
            "no {kind} artefact {id} in {scope}"
        )));
    }
    conn.execute(
        "INSERT INTO champions (scope, kind, artefact_id, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (scope, kind) DO UPDATE SET artefact_id = ?3, updated_at = ?4",
        params![scope, kind, id, now],
    )
    .map_err(db)?;
    Ok(())
}

impl Store {
    pub fn promote_artefact(&self, new: &NewArtefact, now: i64) -> Result<String> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let id = promote_in(&tx, new, now)?;
        tx.commit().map_err(db)?;
        Ok(id)
    }

    pub fn point_champion(&self, scope: &str, kind: &str, id: &str, now: i64) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        point_in(&tx, scope, kind, id, "rolled_back", now)?;
        tx.commit().map_err(db)
    }

    pub fn champion_artefact(&self, scope: &str, kind: &str) -> Result<Option<StoredArtefact>> {
        self.read()
            .query_row(
                &format!(
                    "{ARTEFACT_SELECT} JOIN champions c ON c.artefact_id = a.id WHERE c.scope = ?1 AND c.kind = ?2"
                ),
                params![scope, kind],
                artefact_row,
            )
            .optional()
            .map_err(db)
    }

    pub fn stored_artefacts(&self) -> Result<Vec<StoredArtefact>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!("{ARTEFACT_SELECT} ORDER BY a.created_at, a.id"))
            .map_err(db)?;
        collect(stmt.query_map([], artefact_row).map_err(db)?)
    }

    pub fn learn_events(&self, scope: Option<&str>, limit: usize) -> Result<Vec<LearnEvent>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT id, scope, kind, detail, created_at FROM learn_events
                 WHERE scope = ?1 OR (?1 IS NULL AND scope NOT LIKE 'project:%')
                 ORDER BY created_at DESC, id LIMIT ?2",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![scope, limit.min(i64::MAX as usize) as i64], |r| {
                let detail: String = r.get(3)?;
                Ok(LearnEvent {
                    id: r.get(0)?,
                    scope: r.get(1)?,
                    kind: r.get(2)?,
                    detail: serde_json::from_str(&detail).unwrap_or(Value::Null),
                    created_at: r.get(4)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn record_event(&self, scope: &str, kind: &str, detail: &Value, now: i64) -> Result<()> {
        let text = to_json(detail);
        let id = hash(format!("{scope}\0{kind}\0{now}\0{text}").as_bytes());
        self.write()
            .execute(
                "INSERT OR IGNORE INTO learn_events (id, scope, kind, detail, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, scope, kind, text, now],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn regression_cases(&self) -> Result<Vec<String>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare("SELECT claim_id FROM regression_cases ORDER BY claim_id")
            .map_err(db)?;
        collect(stmt.query_map([], |r| r.get(0)).map_err(db)?)
    }

    fn audit_labels(&self, now: i64) -> Result<(Vec<AuditLabel>, BTreeMap<String, f64>)> {
        self.audit_labels_with(None, now)
    }

    fn audit_labels_with(
        &self,
        relabelled: Option<&HashMap<String, bool>>,
        now: i64,
    ) -> Result<(Vec<AuditLabel>, BTreeMap<String, f64>)> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.collection_id, c.audit_p, c.score, c.scores, c.backend, c.verdict,
                        coalesce((SELECT max(j.created_at) FROM judgements j WHERE j.claim_id = c.id
                            AND j.label_type = 'human' AND j.review_mode IN ('blind', 'adjudication')),
                            c.created_at) AS labelled_at,
                        l.supported, c.artefacts,
                        coalesce((SELECT min(j.created_at) FROM judgements j WHERE j.claim_id = c.id),
                            c.created_at)
                 FROM claims c LEFT JOIN claim_labels l ON l.claim_id = c.id AND l.status = 'trusted'
                 ORDER BY labelled_at, c.created_at, c.id",
            )
            .map_err(db)?;
        let mut rows = stmt.query([]).map_err(db)?;
        let mut labels = Vec::new();
        let mut cuts = BTreeMap::new();
        while let Some(r) = rows.next().map_err(db)? {
            let id: String = r.get(0).map_err(db)?;
            let collection: Option<String> = r.get(1).map_err(db)?;
            let audit_p: f64 = r.get(2).map_err(db)?;
            let score: f64 = r.get(3).map_err(db)?;
            let scores: String = r.get(4).map_err(db)?;
            let backend: String = r.get(5).map_err(db)?;
            let verdict: String = r.get(6).map_err(db)?;
            let supported: Option<i64> = r.get(8).map_err(db)?;
            let scope = scope_of(collection.as_deref());
            let scores: Value = serde_json::from_str(&scores).unwrap_or(Value::Null);
            cuts.insert(scope.clone(), claim_cut(&scores, &backend));
            let label = match relabelled {
                Some(map) => map.get(&id).map(|&b| i64::from(b)),
                None => supported,
            };
            let Some(label) = label else { continue };
            if r.get::<_, i64>(10).map_err(db)? > now {
                continue;
            }
            let artefacts: String = r.get(9).map_err(db)?;
            let artefacts: Value = serde_json::from_str(&artefacts).unwrap_or(Value::Null);
            if !drawn(
                &id,
                Draw::Audit,
                crate::memory::base_audit_p(&artefacts, audit_p),
            ) {
                continue;
            }
            labels.push(AuditLabel {
                example: Example {
                    score: if score.is_nan() {
                        0.5
                    } else {
                        score.clamp(0.0, 1.0)
                    },
                    shipped: verdict == "supported",
                    label: label != 0,
                },
                labelled_at: r.get(7).map_err(db)?,
                id,
                scope,
            });
        }
        Ok((labels, cuts))
    }

    fn last_miss_upper(&self) -> Result<Option<f64>> {
        let summary: Option<String> = self
            .read()
            .query_row(
                "SELECT summary FROM label_runs ORDER BY created_at DESC, id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?;
        Ok(summary
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("miss_bound")?.get("upper")?.as_f64()))
    }

    fn unlabelled_scores(&self, scope: &str) -> Result<Vec<f64>> {
        let conn = self.read();
        let collection = scope.strip_prefix("collection:");
        let mut stmt = conn
            .prepare(
                "SELECT score FROM claims WHERE collection_id IS ?1 ORDER BY created_at DESC, id LIMIT ?2",
            )
            .map_err(db)?;
        let scores: Vec<f64> = collect(
            stmt.query_map(params![collection, UNLABELLED_LIMIT], |r| r.get(0))
                .map_err(db)?,
        )?;
        Ok(scores
            .into_iter()
            .filter(|s| !s.is_nan())
            .map(|s| s.clamp(0.0, 1.0))
            .collect())
    }

    fn champions(&self, scope: &str) -> Result<Champions> {
        let threshold = self.champion_artefact(scope, THRESHOLD)?;
        let calibration = self.champion_artefact(scope, CALIBRATION)?;
        let state = self
            .read()
            .query_row(
                "SELECT reverted_at, reverted_cut, boost_until FROM champions WHERE scope = ?1 AND kind = ?2",
                params![scope, THRESHOLD],
                |r| {
                    Ok((
                        r.get::<_, Option<i64>>(0)?,
                        r.get::<_, Option<f64>>(1)?,
                        r.get::<_, Option<i64>>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(db)?
            .unwrap_or((None, None, None));
        Ok(Champions {
            threshold,
            calibration,
            reverted_at: state.0,
            reverted_cut: state.1,
            boost_until: state.2,
        })
    }

    fn active_holdout(&self, scope: &str) -> Result<Option<(String, Vec<String>, u32)>> {
        let found = self
            .holdouts()?
            .into_iter()
            .find(|h| h.scope == scope && h.retired_at.is_none());
        Ok(found.map(|h| {
            (
                h.id,
                h.claim_ids,
                h.queries_used.clamp(0, i64::from(u32::MAX)) as u32,
            )
        }))
    }

    pub fn take_holdout_query(&self, scope: &str, budget: u32) -> Result<Option<HoldoutRead>> {
        let Some((id, claims, used)) = self.active_holdout(scope)? else {
            return Ok(None);
        };
        if used >= budget {
            return Ok(None);
        }
        self.write()
            .execute(
                "UPDATE holdouts SET queries_used = ?2 WHERE id = ?1",
                params![id, used + 1],
            )
            .map_err(db)?;
        Ok(Some(HoldoutRead {
            seed: u64::from_str_radix(id.get(..16).unwrap_or("0"), 16).unwrap_or(0),
            claims,
            query: used,
        }))
    }

    pub fn artefact_status(&self, id: &str) -> Result<Option<String>> {
        self.read()
            .query_row("SELECT status FROM artefacts WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db)
    }

    pub fn roll_back_kind(
        &self,
        scope: &str,
        kind: &str,
        event: &str,
        detail: Value,
        now: i64,
    ) -> Result<bool> {
        let Some(current) = self.champion_artefact(scope, kind)? else {
            return Ok(false);
        };
        match &current.parent_id {
            Some(parent) => self.point_champion(scope, kind, parent, now)?,
            None => {
                let conn = self.write();
                conn.execute(
                    "UPDATE artefacts SET status = 'rolled_back', status_at = ?2 WHERE id = ?1",
                    params![current.id, now],
                )
                .map_err(db)?;
                conn.execute(
                    "DELETE FROM champions WHERE scope = ?1 AND kind = ?2",
                    params![scope, kind],
                )
                .map_err(db)?;
            }
        }
        self.record_event(
            scope,
            event,
            &json!({ "artefact": current.id, "alarm": detail }),
            now,
        )?;
        Ok(true)
    }

    pub fn noise_charge(&self, settings: &LearnSettings) -> Result<f64> {
        let mut settings = *settings;
        settings.miss_upper = settings.miss_upper.or(self.last_miss_upper()?);
        Ok(settings.charge())
    }

    fn holdout_for(
        &self,
        scope: &str,
        labels: &[&AuditLabel],
        budget: u32,
        now: i64,
        allowed: impl Fn(&Connection) -> Result<bool>,
    ) -> Result<Option<(String, Vec<String>, u32)>> {
        if let Some(found) = self.active_holdout(scope)? {
            if found.2 < budget {
                return Ok(Some(found));
            }
            self.write()
                .execute(
                    "UPDATE holdouts SET retired_at = ?2 WHERE id = ?1",
                    params![found.0, now],
                )
                .map_err(db)?;
        }
        let used: HashSet<String> = self
            .holdouts()?
            .into_iter()
            .filter(|h| h.scope == scope)
            .flat_map(|h| h.claim_ids)
            .collect();
        let fresh: Vec<&&AuditLabel> = labels.iter().filter(|l| !used.contains(&l.id)).collect();
        if fresh.len() < 2 * HOLDOUT_MIN {
            return Ok(None);
        }
        let size = ((fresh.len() as f64 * HOLDOUT_SHARE).ceil() as usize).max(HOLDOUT_MIN);
        let mut ordered: Vec<&str> = fresh.iter().map(|l| l.id.as_str()).collect();
        ordered.sort_by(|a, b| unit("holdout", &[a]).total_cmp(&unit("holdout", &[b])));
        let ids: Vec<String> = ordered.iter().take(size).map(|s| s.to_string()).collect();
        let id = hash(format!("{scope}\0{}", ids.join("\0")).as_bytes());
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let read: Vec<&str> = labels.iter().map(|l| l.id.as_str()).collect();
        if !all_kept(&tx, "claims", &read)? || !allowed(&tx)? {
            return Ok(None);
        }
        tx.execute(
            "INSERT OR IGNORE INTO holdouts (id, scope, claim_ids, query_budget) VALUES (?1, ?2, ?3, ?4)",
            params![id, scope, to_json(&ids), budget],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(Some((id, ids, 0)))
    }

    pub(crate) fn holdout_among(
        &self,
        project: &str,
        ignored: &[IgnoredPeriod],
        claims: &HashSet<String>,
        now: i64,
    ) -> Result<bool> {
        let (labels, _) = self.audit_labels(now)?;
        let mine: Vec<&AuditLabel> = labels.iter().filter(|l| claims.contains(&l.id)).collect();
        Ok(self
            .holdout_for(
                &project_scope(project),
                &mine,
                DEFAULT_QUERY_BUDGET,
                now,
                |tx| still_learning(tx, project, ignored),
            )?
            .is_some())
    }

    pub fn learn(&self, settings: &LearnSettings, now: i64) -> Result<Vec<LearnReport>> {
        let mut settings = *settings;
        settings.miss_upper = settings.miss_upper.or(self.last_miss_upper()?);
        if let Some(champion) = self.champion_recipe()?
            && settings.eta == recipe::DEFAULT_ETA
        {
            settings.eta = champion.eta;
        }
        let (labels, cuts) = self.audit_labels(now)?;
        let held: HashSet<String> = self
            .holdouts()?
            .into_iter()
            .filter(|h| h.retired_at.is_none())
            .flat_map(|h| h.claim_ids)
            .collect();
        let pooled: Vec<&AuditLabel> = labels.iter().filter(|l| !held.contains(&l.id)).collect();
        let mut reports = Vec::new();
        for (scope, &global_cut) in &cuts {
            let mine: Vec<&AuditLabel> = labels.iter().filter(|l| &l.scope == scope).collect();
            if mine.is_empty() {
                continue;
            }
            reports.push(self.learn_scope(scope, global_cut, &mine, &pooled, &settings, now)?);
        }
        self.refresh_memory_gates(now)?;
        self.roll_back_recipe(&reports, now)?;
        self.roll_back_learners(&reports, now)?;
        self.judge_recipe(&settings, now)?;
        for scope in cuts.keys() {
            self.refresh_display(scope, now)?;
        }
        Ok(reports)
    }

    fn learn_scope(
        &self,
        scope: &str,
        global_cut: f64,
        mine: &[&AuditLabel],
        pooled: &[&AuditLabel],
        settings: &LearnSettings,
        now: i64,
    ) -> Result<LearnReport> {
        let mut config = recipe::Settings::new(global_cut);
        config.alpha = settings.alpha;
        config.delta = settings.delta;
        config.noise = settings.charge();
        config.eta = settings.eta;
        let holdout = self.holdout_for(scope, mine, config.query_budget, now, |_| Ok(true))?;
        let held: HashSet<&str> = holdout
            .iter()
            .flat_map(|h| h.1.iter().map(String::as_str))
            .collect();
        let (test, train): (Vec<&&AuditLabel>, Vec<&&AuditLabel>) =
            mine.iter().partition(|l| held.contains(l.id.as_str()));
        let champions = self.champions(scope)?;
        let since = champions.reverted_at.unwrap_or(i64::MIN);
        let stream: Vec<&&AuditLabel> = mine.iter().filter(|l| l.labelled_at > since).collect();
        let examples =
            |rows: &[&&AuditLabel]| -> Vec<Example> { rows.iter().map(|l| l.example).collect() };
        let calibration = champions.calibration.as_ref();
        let champion = Champion {
            cut: number(champions.threshold.as_ref(), "cut").unwrap_or(global_cut),
            certified: number(champions.threshold.as_ref(), "certified").unwrap_or(global_cut),
            platt: Platt {
                alpha: number(calibration, "alpha").unwrap_or(1.0),
                beta: number(calibration, "beta").unwrap_or(0.0),
            },
        };
        config.seed = holdout.as_ref().map_or(0, |h| {
            u64::from_str_radix(h.0.get(..16).unwrap_or("0"), 16).unwrap_or(0)
        });
        let used = holdout.as_ref().map_or(0, |h| h.2);
        let train_examples = examples(&train);
        let holdout_examples = examples(&test);
        let stream_examples = examples(&stream);
        let unlabelled = self.unlabelled_scores(scope)?;
        let global: Vec<Labelled> = pooled
            .iter()
            .map(|l| Labelled {
                score: l.example.score,
                label: l.example.label,
            })
            .collect();
        let mut out = recipe::run(
            &Data {
                train: &train_examples,
                holdout: &holdout_examples,
                stream: &stream_examples,
                global: &global,
                unlabelled: &unlabelled,
                queries_used: used,
                start: champions.reverted_cut.unwrap_or(global_cut),
            },
            champion,
            &config,
        )
        .map_err(|e| Error::Storage(format!("learn {scope}: {e}")))?;
        if let Some(h) = &holdout {
            self.write()
                .execute(
                    "UPDATE holdouts SET queries_used = ?2 WHERE id = ?1",
                    params![h.0, out.queries_used],
                )
                .map_err(db)?;
        }
        let probes: Vec<f64> = self
            .probes(Some(scope))?
            .iter()
            .filter_map(|p| p.score)
            .collect();
        if out.promoted_cut
            && !lumen_stats::gate::probe_gate(&probes, champion.cut, out.champion.cut)
        {
            out.promoted_cut = false;
            out.champion.cut = champion.cut;
        }
        let mut ids: Vec<&str> = train.iter().map(|l| l.id.as_str()).collect();
        ids.sort_unstable();
        let train_hash = hash(ids.join("\0").as_bytes());
        if !self.apply(
            scope,
            global_cut,
            &out,
            mine,
            pooled,
            &stream,
            &train_hash,
            now,
        )? {
            let kept = self.champions(scope)?.threshold;
            return Ok(LearnReport {
                scope: scope.to_string(),
                audit_labels: mine.len(),
                cut: number(kept.as_ref(), "cut").unwrap_or(global_cut),
                certified_cut: number(kept.as_ref(), "certified").unwrap_or(global_cut),
                rolled_back: false,
                promoted: Vec::new(),
                gates: Vec::new(),
            });
        }
        let mut promoted = Vec::new();
        if out.promoted_cut {
            promoted.push(THRESHOLD.to_string());
        }
        if out.promoted_platt {
            promoted.push(CALIBRATION.to_string());
        }
        Ok(LearnReport {
            scope: scope.to_string(),
            audit_labels: mine.len(),
            cut: out.champion.cut,
            certified_cut: out.certified,
            rolled_back: out.rolled_back,
            promoted,
            gates: out
                .cut_report
                .iter()
                .chain(out.platt_report.iter())
                .map(gate_json)
                .collect(),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn apply(
        &self,
        scope: &str,
        global_cut: f64,
        out: &Outcome,
        labels: &[&AuditLabel],
        pooled: &[&AuditLabel],
        stream: &[&&AuditLabel],
        train_hash: &str,
        now: i64,
    ) -> Result<bool> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let ids: Vec<&str> = labels.iter().map(|l| l.id.as_str()).collect();
        let others: Vec<&str> = pooled.iter().map(|l| l.id.as_str()).collect();
        if !all_kept(&tx, "claims", &ids)? || !all_kept(&tx, "claims", &others)? {
            return Ok(false);
        }
        let threshold = |report: Option<Value>| NewArtefact {
            kind: THRESHOLD,
            scope,
            base_model: "lumen-verify",
            train_labels_hash: train_hash,
            payload: json!({
                "cut": out.champion.cut,
                "certified": out.certified,
                "global_cut": global_cut,
            }),
            gate_report: report,
        };
        let event = |kind: &str, detail: Value| -> Result<()> {
            let id = hash(format!("{scope}\0{kind}\0{now}\0{}", to_json(&detail)).as_bytes());
            tx.execute(
                "INSERT OR IGNORE INTO learn_events (id, scope, kind, detail, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, scope, kind, to_json(&detail), now],
            )
            .map_err(db)?;
            Ok(())
        };
        if out.rolled_back {
            let failed: Option<String> = tx
                .query_row(
                    "SELECT artefact_id FROM champions WHERE scope = ?1 AND kind = ?2",
                    params![scope, THRESHOLD],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db)?;
            let id = promote_in(&tx, &threshold(None), now)?;
            if let Some(failed) = failed.as_deref().filter(|f| *f != id) {
                tx.execute(
                    "UPDATE artefacts SET status = 'rolled_back', status_at = ?2 WHERE id = ?1",
                    params![failed, now],
                )
                .map_err(db)?;
            }
            let upto = out.drift.alarm.map_or(stream.len(), |i| i + 1);
            let cases: Vec<&str> = stream
                .iter()
                .take(upto)
                .filter(|l| l.example.shipped && !l.example.label)
                .map(|l| l.id.as_str())
                .collect();
            for claim in &cases {
                tx.execute(
                    "INSERT OR IGNORE INTO regression_cases (claim_id, scope, artefact_id, created_at)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![claim, scope, failed, now],
                )
                .map_err(db)?;
            }
            tx.execute(
                "UPDATE champions SET reverted_at = ?3, reverted_cut = ?4, boost_until = ?5
                 WHERE scope = ?1 AND kind = ?2",
                params![
                    scope,
                    THRESHOLD,
                    stream.last().map_or(now, |l| l.labelled_at),
                    out.champion.cut,
                    now.saturating_add(BOOST_DAYS * DAY_MS)
                ],
            )
            .map_err(db)?;
            event(
                "alarm",
                json!({ "reverted_to": out.champion.cut, "rolled_back": failed, "regression_cases": cases.len() }),
            )?;
            roll_back_projects(&tx, scope, now)?;
        } else if out.promoted_cut {
            let report = out.cut_report.as_ref().map(gate_json);
            let id = promote_in(&tx, &threshold(report), now)?;
            event(
                "promoted",
                json!({ "artefact": id, "cut": out.champion.cut }),
            )?;
        } else if let Some(report) = out.cut_report.as_ref().filter(|r| !r.passed) {
            event("kept_champion", gate_json(report))?;
        }
        if out.promoted_platt {
            let id = promote_in(
                &tx,
                &NewArtefact {
                    kind: CALIBRATION,
                    scope,
                    base_model: "lumen-verify",
                    train_labels_hash: train_hash,
                    payload: json!({
                        "alpha": out.champion.platt.alpha,
                        "beta": out.champion.platt.beta,
                        "display_alpha": out.display.alpha,
                        "display_beta": out.display.beta,
                        "prevalence": out.prevalence,
                    }),
                    gate_report: out.platt_report.as_ref().map(gate_json),
                },
                now,
            )?;
            event("promoted", json!({ "artefact": id, "kind": CALIBRATION }))?;
        }
        tx.commit().map_err(db)?;
        drop(conn);
        if out.rolled_back {
            let cases: Vec<String> = self.regression_cases()?;
            self.nominate_claims(&cases)?;
        }
        Ok(true)
    }

    fn roll_back_learners(&self, reports: &[LearnReport], now: i64) -> Result<()> {
        let alarmed: Vec<&LearnReport> = reports.iter().filter(|r| r.rolled_back).collect();
        if alarmed.is_empty() {
            return Ok(());
        }
        let names: Vec<&str> = alarmed.iter().map(|r| r.scope.as_str()).collect();
        for report in &alarmed {
            if report.scope != DEPLOYMENT {
                self.roll_back_kind(
                    &report.scope,
                    crate::rerank::RERANKER,
                    "reranker_rolled_back",
                    json!(report.scope),
                    now,
                )?;
            }
        }
        self.roll_back_kind(
            DEPLOYMENT,
            crate::adapter::VERIFIER,
            "adapter_rolled_back",
            json!(names),
            now,
        )?;
        Ok(())
    }

    pub fn learn_status(&self, now: i64) -> Result<LearnStatus> {
        let (labels, cuts) = self.audit_labels(now)?;
        let mut scopes = Vec::new();
        for (scope, &global_cut) in &cuts {
            let champions = self.champions(scope)?;
            let holdout = self.active_holdout(scope)?.map_or(0, |h| h.1.len());
            let cut = number(champions.threshold.as_ref(), "cut").unwrap_or(global_cut);
            let certified_cut =
                number(champions.threshold.as_ref(), "certified").unwrap_or(global_cut);
            let mine: Vec<&AuditLabel> = labels.iter().filter(|l| &l.scope == scope).collect();
            let released: Vec<bool> = mine
                .iter()
                .filter(|l| recipe::supported(l.example.score, l.example.shipped, cut, global_cut))
                .map(|l| l.example.label)
                .collect();
            let risk = if released.is_empty() {
                None
            } else {
                let errors = released.iter().filter(|y| !**y).count() as u64;
                lumen_stats::cp_interval(errors, released.len() as u64, 1.0 - recipe::DELTA)
                    .ok()
                    .map(|(lower, upper)| Interval { lower, upper })
            };
            let points: Vec<Labelled> = mine
                .iter()
                .map(|l| Labelled {
                    score: l.example.score,
                    label: l.example.label,
                })
                .collect();
            let probability_at_cut = venn_abers(&points, cut.clamp(0.0, 1.0))
                .ok()
                .flatten()
                .map(|(lower, upper)| Interval { lower, upper });
            let alarms = self
                .learn_events(Some(scope), 200)?
                .into_iter()
                .filter(|e| e.kind == "alarm")
                .collect();
            scopes.push(ScopeStatus {
                scope: scope.clone(),
                global_cut,
                cut,
                certified_cut,
                audit_labels: mine.len(),
                holdout,
                risk,
                probability_at_cut,
                boosted: champions.boost_until.is_some_and(|t| t > now),
                champions: champions
                    .threshold
                    .into_iter()
                    .chain(champions.calibration)
                    .collect(),
                alarms,
                memory: self.memory_gate(scope)?,
                display: self.display_status(scope, now)?,
            });
        }
        if scopes.is_empty() {
            let backend_default = registry_cut("verifier");
            scopes.push(ScopeStatus {
                scope: DEPLOYMENT.to_string(),
                global_cut: backend_default,
                cut: backend_default,
                certified_cut: backend_default,
                audit_labels: 0,
                holdout: 0,
                risk: None,
                probability_at_cut: None,
                boosted: false,
                champions: Vec::new(),
                alarms: Vec::new(),
                memory: None,
                display: None,
            });
        }
        let consolidation = self
            .learn_events(Some(DEPLOYMENT), 200)?
            .into_iter()
            .find(|e| e.kind == "consolidation");
        Ok(LearnStatus {
            alpha: recipe::ALPHA,
            scopes,
            consolidation,
        })
    }
}

#[cfg(test)]
mod tests;
