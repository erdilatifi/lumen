use lumen_core::{Error, Result};
use lumen_stats::calibrate::Platt;
use lumen_stats::display::{Decision, DisplayLabel, due, look};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;

use super::{
    ARTEFACT_SELECT, NewArtefact, StoredArtefact, artefact_row, point_in, promote_in, scope_of,
};
use crate::learning::{ClaimRecord, claim_cut, hash};
use crate::memory::base_audit_p;
use crate::meta::{Store, collect, db, to_json};
use crate::sampling::{Draw, drawn};

pub const DISPLAY: &str = "display";
pub const DISPLAY_LABELS: usize = 1000;
const RELIABILITY_BINS: usize = 10;
const SHOWN: &str = "shown";
const WAITING_FOR_FIT: &str = "waiting_for_fit";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ReliabilityBin {
    pub from: f64,
    pub to: f64,
    pub labels: usize,
    pub mean_score: f64,
    pub mean_probability: f64,
    pub supported: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayFit {
    pub alpha: f64,
    pub beta: f64,
    pub backend: String,
    pub verifier: String,
    pub since: Option<i64>,
    pub look: usize,
    pub labels: usize,
    pub answers: usize,
    pub decision: String,
    pub gain: Option<f64>,
    pub gain_lower: Option<f64>,
    pub reliability: Vec<ReliabilityBin>,
    pub fitted_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct DisplayStatus {
    pub labels: usize,
    pub waiting: usize,
    pub shown: bool,
    pub reason: Option<String>,
    pub fitted_at: Option<i64>,
    pub reliability: Vec<ReliabilityBin>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Displayed {
    Probability(f64),
    NotEnoughLabels,
    Hidden,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DisplayChecker {
    backend: String,
    verifier: String,
}

impl DisplayChecker {
    fn new(backend: &str, model_id: &str) -> Self {
        let entries: Vec<&str> = model_id
            .split(';')
            .filter(|entry| entry.starts_with("verifier:"))
            .collect();
        Self {
            backend: backend.to_string(),
            verifier: entries.join(";"),
        }
    }
}

struct Label {
    claim: String,
    answer: String,
    score: f64,
    supported: bool,
}

#[derive(Default)]
struct Labels {
    trusted: Vec<Label>,
    waiting: usize,
}

fn follows_score(verdict: &str, score: f64, scores: &Value, backend: &str, extra: &Value) -> bool {
    let from_memory = extra["memory"]["applied"] == true;
    (0.0..=1.0).contains(&score)
        && !from_memory
        && (verdict == "supported") == (score >= claim_cut(scores, backend))
}

fn reliability(points: &[DisplayLabel], fit: &Platt) -> Vec<ReliabilityBin> {
    let bins = RELIABILITY_BINS as f64;
    (0..RELIABILITY_BINS)
        .filter_map(|bin| {
            let inside: Vec<(&DisplayLabel, f64)> = points
                .iter()
                .map(|p| (p, fit.probability(p.score)))
                .filter(|(_, shown)| ((shown * bins) as usize).min(RELIABILITY_BINS - 1) == bin)
                .collect();
            let labels = inside.len();
            let mean = |total: f64| total / labels as f64;
            (labels > 0).then(|| ReliabilityBin {
                from: bin as f64 / bins,
                to: (bin + 1) as f64 / bins,
                labels,
                mean_score: mean(inside.iter().map(|(p, _)| p.score).sum()),
                mean_probability: mean(inside.iter().map(|(_, shown)| shown).sum()),
                supported: inside.iter().filter(|(p, _)| p.label).count(),
            })
        })
        .collect()
}

fn decision_name(decision: Decision) -> &'static str {
    match decision {
        Decision::Shown => SHOWN,
        Decision::TooFewLabels => "too_few_labels",
        Decision::TooFewAnswers => "too_few_answers",
        Decision::OneClass => "one_class",
        Decision::SlopeNotPositive => "slope_not_positive",
        Decision::NoProvenGain => "no_proven_gain",
    }
}

impl DisplayFit {
    fn read(artefact: &StoredArtefact) -> Option<Self> {
        serde_json::from_value(artefact.payload.clone()).ok()
    }

    fn made_by(&self, checker: &DisplayChecker) -> bool {
        self.backend == checker.backend && self.verifier == checker.verifier
    }

    pub fn shown(&self) -> bool {
        self.decision == SHOWN
    }
}

pub fn displayed(
    fit: Option<&DisplayFit>,
    newest: Option<&DisplayChecker>,
    claim: &ClaimRecord,
) -> Displayed {
    let follows = follows_score(
        &claim.verdict,
        claim.score,
        &claim.scores,
        &claim.backend,
        &claim.artefacts,
    );
    if claim.collection_id.is_none() || !follows {
        return Displayed::Hidden;
    }
    let checker = DisplayChecker::new(&claim.backend, &claim.model_id);
    match fit.filter(|f| f.made_by(&checker)) {
        None if newest == Some(&checker) => Displayed::NotEnoughLabels,
        None => Displayed::Hidden,
        Some(f) if f.shown() => Displayed::Probability(
            Platt {
                alpha: f.alpha,
                beta: f.beta,
            }
            .probability(claim.score),
        ),
        Some(_) => Displayed::Hidden,
    }
}

impl Displayed {
    pub fn percent(&self) -> Option<u8> {
        match self {
            Self::Probability(p) => Some((p * 100.0).round().clamp(1.0, 99.0) as u8),
            _ => None,
        }
    }
}

impl Store {
    pub(super) fn display_status(&self, scope: &str, now: i64) -> Result<Option<DisplayStatus>> {
        let Some(collection) = scope.strip_prefix("collection:") else {
            return Ok(None);
        };
        let Some(checker) = self.newest_checker(collection)? else {
            return Ok(None);
        };
        let since = self.last_alarm(scope)?;
        let found = self.display_labels(collection, &checker, since, now)?;
        let (labels, waiting) = (found.trusted.len(), found.waiting);
        let fit = self
            .display_fit(collection)?
            .filter(|f| f.made_by(&checker));
        let missing = match due(labels, None) {
            Some(_) => WAITING_FOR_FIT,
            None => decision_name(Decision::TooFewLabels),
        };
        Ok(Some(match fit {
            Some(f) => DisplayStatus {
                labels,
                waiting,
                shown: f.shown(),
                reason: (!f.shown()).then(|| f.decision.clone()),
                fitted_at: Some(f.fitted_at),
                reliability: f.reliability,
            },
            None => DisplayStatus {
                labels,
                waiting,
                shown: false,
                reason: Some(missing.to_string()),
                fitted_at: None,
                reliability: Vec::new(),
            },
        }))
    }

    pub fn display_fit(&self, collection: &str) -> Result<Option<DisplayFit>> {
        let scope = scope_of(Some(collection));
        let since = self.last_alarm(&scope)?;
        Ok(self
            .champion_artefact(&scope, DISPLAY)?
            .and_then(|a| DisplayFit::read(&a))
            .filter(|f| f.since == since))
    }

    pub(super) fn refresh_display(&self, scope: &str, now: i64) -> Result<()> {
        let Some(collection) = scope.strip_prefix("collection:") else {
            return Ok(());
        };
        let Some(checker) = self.newest_checker(collection)? else {
            return Ok(());
        };
        let since = self.last_alarm(scope)?;
        let stored = self.champion_artefact(scope, DISPLAY)?;
        let live = stored
            .as_ref()
            .and_then(DisplayFit::read)
            .filter(|f| f.since == since && f.made_by(&checker));
        if let Some(old) = stored.filter(|_| live.is_none()) {
            self.withdraw_display(scope, &old.id, now)?;
        }
        let live = match live {
            Some(fit) => Some(fit),
            None => self.restore_display(scope, &checker, since, now)?,
        };
        let labels = self
            .display_labels(collection, &checker, since, now)?
            .trusted;
        let Some(reached) = due(labels.len(), live.map(|f| f.look)) else {
            return Ok(());
        };
        let newest = &labels[labels.len().saturating_sub(DISPLAY_LABELS)..];
        let points: Vec<DisplayLabel> = newest
            .iter()
            .map(|l| DisplayLabel {
                score: l.score,
                label: l.supported,
                answer: &l.answer,
            })
            .collect();
        let found =
            look(&points).map_err(|e| Error::Storage(format!("display fit {scope}: {e}")))?;
        let fit = DisplayFit {
            alpha: found.fit.alpha,
            beta: found.fit.beta,
            backend: checker.backend,
            verifier: checker.verifier,
            since,
            look: reached,
            labels: found.labels,
            answers: found.answers,
            decision: decision_name(found.decision).to_string(),
            gain: found.gain.map(|g| g.mean),
            gain_lower: found.gain.map(|g| g.lower()),
            reliability: reliability(&points, &found.fit),
            fitted_at: now,
        };
        let mut ids: Vec<&str> = newest.iter().map(|l| l.claim.as_str()).collect();
        ids.sort_unstable();
        self.store_display(scope, &fit, &ids, now)
    }

    fn store_display(
        &self,
        scope: &str,
        fit: &DisplayFit,
        claims: &[&str],
        now: i64,
    ) -> Result<()> {
        let payload = serde_json::to_value(fit).map_err(|e| Error::Storage(e.to_string()))?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let kept: usize = tx
            .query_row(
                "SELECT count(*) FROM claims WHERE id IN (SELECT value FROM json_each(?1))",
                [to_json(&claims)],
                |r| r.get::<_, i64>(0),
            )
            .map_err(db)? as usize;
        if kept != claims.len() {
            return Ok(());
        }
        promote_in(
            &tx,
            &NewArtefact {
                kind: DISPLAY,
                scope,
                base_model: "lumen-verify",
                train_labels_hash: &hash(claims.join("\0").as_bytes()),
                payload,
                gate_report: None,
            },
            now,
        )?;
        tx.commit().map_err(db)
    }

    fn withdraw_display(&self, scope: &str, id: &str, now: i64) -> Result<()> {
        let detail = to_json(&json!({ "artefact": id }));
        let event = hash(format!("{scope}\0display_withdrawn\0{now}\0{detail}").as_bytes());
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let changed = tx
            .execute(
                "UPDATE artefacts SET status = 'rolled_back', status_at = ?2
                 WHERE id = ?1 AND status = 'champion'",
                params![id, now],
            )
            .map_err(db)?;
        if changed == 0 {
            return Ok(());
        }
        tx.execute(
            "DELETE FROM champions WHERE scope = ?1 AND kind = ?2",
            params![scope, DISPLAY],
        )
        .map_err(db)?;
        tx.execute(
            "INSERT OR IGNORE INTO learn_events (id, scope, kind, detail, created_at)
             VALUES (?1, ?2, 'display_withdrawn', ?3, ?4)",
            params![event, scope, detail, now],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    fn restore_display(
        &self,
        scope: &str,
        checker: &DisplayChecker,
        since: Option<i64>,
        now: i64,
    ) -> Result<Option<DisplayFit>> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let earlier: Vec<StoredArtefact> = {
            let mut stmt = tx
                .prepare(&format!(
                    "{ARTEFACT_SELECT} WHERE a.scope = ?1 AND a.kind = ?2 AND a.status = 'rolled_back'
                     ORDER BY a.created_at, a.id"
                ))
                .map_err(db)?;
            collect(
                stmt.query_map(params![scope, DISPLAY], artefact_row)
                    .map_err(db)?,
            )?
        };
        let Some((id, fit)) = earlier
            .into_iter()
            .filter_map(|a| DisplayFit::read(&a).map(|fit| (a.id, fit)))
            .filter(|(_, fit)| fit.since == since && fit.made_by(checker))
            .max_by_key(|(_, fit)| fit.look)
        else {
            return Ok(None);
        };
        let detail = to_json(&json!({ "artefact": id }));
        let event = hash(format!("{scope}\0display_restored\0{now}\0{detail}").as_bytes());
        point_in(&tx, scope, DISPLAY, &id, "retired", now)?;
        tx.execute(
            "INSERT OR IGNORE INTO learn_events (id, scope, kind, detail, created_at)
             VALUES (?1, ?2, 'display_restored', ?3, ?4)",
            params![event, scope, detail, now],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(Some(fit))
    }

    fn last_alarm(&self, scope: &str) -> Result<Option<i64>> {
        self.read()
            .query_row(
                "SELECT max(created_at) FROM learn_events WHERE scope = ?1 AND kind = 'alarm'",
                [scope],
                |r| r.get(0),
            )
            .map_err(db)
    }

    pub fn newest_checker(&self, collection: &str) -> Result<Option<DisplayChecker>> {
        self.read()
            .query_row(
                "SELECT backend, model_id FROM claims WHERE collection_id = ?1
                 ORDER BY created_at DESC, id DESC LIMIT 1",
                [collection],
                |r| {
                    let (backend, model_id): (String, String) = (r.get(0)?, r.get(1)?);
                    Ok(DisplayChecker::new(&backend, &model_id))
                },
            )
            .optional()
            .map_err(db)
    }

    fn display_labels(
        &self,
        collection: &str,
        checker: &DisplayChecker,
        since: Option<i64>,
        now: i64,
    ) -> Result<Labels> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT c.id, c.trace_id, c.score, c.scores, c.verdict, c.model_id, c.audit_p, c.artefacts,
                        CASE l.status WHEN 'trusted' THEN l.supported END,
                        coalesce((SELECT max(j.created_at) FROM judgements j WHERE j.claim_id = c.id
                            AND j.label_type = 'human' AND j.review_mode IN ('blind', 'adjudication')),
                            c.created_at) AS labelled_at
                 FROM claims c JOIN claim_labels l ON l.claim_id = c.id
                 WHERE c.collection_id = ?1 AND c.backend = ?2
                   AND ((l.status = 'trusted' AND l.supported IS NOT NULL)
                     OR l.status IN ('needs_second_label', 'adjudicate'))
                   AND coalesce((SELECT min(j.created_at) FROM judgements j WHERE j.claim_id = c.id),
                            c.created_at) <= ?3
                 ORDER BY labelled_at, c.created_at, c.id",
            )
            .map_err(db)?;
        let mut rows = stmt
            .query(params![collection, checker.backend, now])
            .map_err(db)?;
        let mut labels = Labels::default();
        while let Some(r) = rows.next().map_err(db)? {
            let labelled_at: i64 = r.get(9).map_err(db)?;
            let model_id: String = r.get(5).map_err(db)?;
            if since.is_some_and(|alarm| labelled_at <= alarm)
                || DisplayChecker::new(&checker.backend, &model_id) != *checker
            {
                continue;
            }
            let json = |i: usize| -> Result<Value> {
                let text: String = r.get(i).map_err(db)?;
                Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
            };
            let (scores, extra) = (json(3)?, json(7)?);
            let claim: String = r.get(0).map_err(db)?;
            let audit_p: f64 = r.get(6).map_err(db)?;
            let score: f64 = r.get(2).map_err(db)?;
            let verdict: String = r.get(4).map_err(db)?;
            if !drawn(&claim, Draw::Audit, base_audit_p(&extra, audit_p))
                || !follows_score(&verdict, score, &scores, &checker.backend, &extra)
            {
                continue;
            }
            let Some(supported) = r.get::<_, Option<i64>>(8).map_err(db)? else {
                labels.waiting += 1;
                continue;
            };
            labels.trusted.push(Label {
                claim,
                answer: r.get(1).map_err(db)?,
                score,
                supported: supported != 0,
            });
        }
        Ok(labels)
    }
}

#[cfg(test)]
mod tests;
