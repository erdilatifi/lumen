use std::collections::{HashMap, HashSet};

use lumen_core::{Error, Result};
use lumen_stats::labels;
use lumen_stats::recipe::{self, Champion, Data, Example};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    AuditLabel, DAY_MS, DEPLOYMENT, LearnReport, LearnSettings, StoredArtefact, artefact_row,
};
use crate::labels::LabelSettings;
use crate::learning::hash;
use crate::meta::{Store, collect, db, to_json};

pub const RECIPE: &str = "recipe";
pub const RECIPE_FORMAT: &str = "lumen-recipe/1";
pub const SHADOW_DAYS: i64 = 14;
pub const SHADOW_CLAIMS: i64 = 200;
const SHADOW: &str = "shadow";
const EPSILON: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoopRecipe {
    pub prior_strength: f64,
    pub accept_threshold: f64,
    pub rereview: f64,
    pub eta: f64,
    pub audit_p: f64,
}

impl Default for LoopRecipe {
    fn default() -> Self {
        Self {
            prior_strength: labels::Prior::default().strength,
            accept_threshold: labels::ACCEPT_THRESHOLD,
            rereview: labels::Settings::default().rereview,
            eta: recipe::DEFAULT_ETA,
            audit_p: crate::sampling::Sampling::default().audit_p,
        }
    }
}

impl LoopRecipe {
    pub fn check(&self) -> Result<()> {
        for (name, value, low, high) in [
            ("prior_strength", self.prior_strength, 2.0, 50.0),
            (
                "accept_threshold",
                self.accept_threshold,
                labels::ACCEPT_THRESHOLD,
                0.99,
            ),
            ("rereview", self.rereview, 0.05, 0.4),
            ("eta", self.eta, 0.001, 0.05),
            ("audit_p", self.audit_p, 0.02, 0.1),
        ] {
            if !(low..=high).contains(&value) {
                return Err(Error::Invalid(format!(
                    "recipe {name} {value} is outside {low} to {high}"
                )));
            }
        }
        Ok(())
    }
}

pub fn fixed_knobs() -> Value {
    json!({
        "ltt_grid_step": 0.05,
        "active_weight": "uncertainty",
        "l3": { "option": "gates", "lora_rank": 8, "gamma": 1.0, "mu": 1.0, "nu": 0.01 },
    })
}

#[derive(Debug, Clone, Deserialize)]
struct Document {
    format: String,
    generation: u32,
    #[serde(default)]
    parent: Option<String>,
    knobs: LoopRecipe,
    fixed: Value,
    #[serde(default)]
    domains: std::collections::BTreeMap<String, LoopRecipe>,
    evidence: Value,
}

struct Plan {
    scope: String,
    global_cut: f64,
    champion_cut: f64,
    challenger_cut: f64,
    holdout: Vec<Example>,
    train: Vec<Example>,
    holdout_id: Option<String>,
    queries: u32,
    flips: Vec<String>,
}

fn gate(name: String, passed: bool, value: f64, bound: f64) -> Value {
    json!({ "name": name, "required": true, "passed": passed, "value": value, "bound": bound })
}

impl Store {
    pub fn stage_recipe(&self, document: &Value, domain: Option<&str>, now: i64) -> Result<String> {
        let parsed: Document = serde_json::from_value(document.clone())
            .map_err(|e| Error::Invalid(format!("not a recipe: {e}")))?;
        if parsed.format != RECIPE_FORMAT {
            return Err(Error::Invalid(format!(
                "recipe format {} is not {RECIPE_FORMAT}",
                parsed.format
            )));
        }
        if parsed.fixed != fixed_knobs() {
            return Err(Error::Invalid(
                "this version cannot apply a recipe that changes a fixed knob".into(),
            ));
        }
        for recipe in parsed.domains.values() {
            recipe.check()?;
        }
        let knobs = match domain {
            None => parsed.knobs,
            Some(name) => *parsed
                .domains
                .get(name)
                .ok_or_else(|| Error::Invalid(format!("the recipe has no domain {name}")))?,
        };
        knobs.check()?;
        let payload = json!({
            "format": RECIPE_FORMAT,
            "generation": parsed.generation,
            "parent": parsed.parent,
            "domain": domain,
            "knobs": knobs,
            "fixed": parsed.fixed,
            "domains": parsed.domains,
            "evidence": parsed.evidence,
        });
        let text = to_json(&payload);
        let id = hash(format!("{RECIPE}\0{text}").as_bytes());
        let parent = self.champion_artefact(DEPLOYMENT, RECIPE)?.map(|a| a.id);
        {
            let conn = self.write();
            let known: Option<String> = conn
                .query_row(
                    "SELECT status FROM artefacts WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(db)?;
            if let Some(status) = known {
                return Err(Error::Invalid(format!(
                    "this recipe was already staged and is {status}"
                )));
            }
            conn.execute(
                "UPDATE artefacts SET status = 'superseded', status_at = ?1 WHERE kind = ?2 AND status = ?3",
                params![now, RECIPE, SHADOW],
            )
            .map_err(db)?;
            conn.execute(
                "INSERT INTO artefacts (id, kind, scope, parent_id, base_model, train_labels_hash, status,
                 gate_report, path, created_at, status_at, payload)
                 VALUES (?1, ?2, ?3, ?4, 'lumen-verify', ?5, ?6, NULL, NULL, ?7, ?7, ?8)",
                params![id, RECIPE, DEPLOYMENT, parent, hash(text.as_bytes()), SHADOW, now, text],
            )
            .map_err(db)?;
        }
        self.record_event(DEPLOYMENT, "recipe_staged", &json!({ "artefact": id }), now)?;
        Ok(id)
    }

    pub fn recipes(&self) -> Result<Vec<StoredArtefact>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{} WHERE a.kind = ?1 ORDER BY a.created_at, a.id",
                super::ARTEFACT_SELECT
            ))
            .map_err(db)?;
        collect(stmt.query_map([RECIPE], artefact_row).map_err(db)?)
    }

    pub fn champion_recipe(&self) -> Result<Option<LoopRecipe>> {
        Ok(self
            .champion_artefact(DEPLOYMENT, RECIPE)?
            .and_then(|a| serde_json::from_value(a.payload.get("knobs")?.clone()).ok())
            .filter(|r: &LoopRecipe| r.check().is_ok()))
    }

    pub(crate) fn with_champion_recipe(&self, settings: &LabelSettings) -> Result<LabelSettings> {
        let mut out = settings.clone();
        if let Some(recipe) = self.champion_recipe()? {
            apply_labels(&mut out, &recipe, &LoopRecipe::default());
        }
        Ok(out)
    }

    fn plans(
        &self,
        challenger: &LoopRecipe,
        settings: &LearnSettings,
        now: i64,
    ) -> Result<Vec<Plan>> {
        let champion = self.champion_recipe()?.unwrap_or_default();
        let (current, cuts) = self.audit_labels_with(None, now)?;
        let relabelled = if same_labelling(&champion, challenger) {
            current.clone()
        } else {
            let mut labelling = LabelSettings::default();
            apply_labels(&mut labelling, challenger, &LoopRecipe::default());
            let challenger_labels: HashMap<String, bool> = self.dry_labels(&labelling)?;
            self.audit_labels_with(Some(&challenger_labels), now)?.0
        };
        let mut plans = Vec::new();
        for (scope, &global_cut) in &cuts {
            let mine: Vec<&AuditLabel> = current.iter().filter(|l| &l.scope == scope).collect();
            let theirs: Vec<&AuditLabel> =
                relabelled.iter().filter(|l| &l.scope == scope).collect();
            if mine.is_empty() {
                continue;
            }
            let holdout = self.active_holdout(scope)?;
            let held: HashSet<&str> = holdout
                .iter()
                .flat_map(|h| h.1.iter().map(String::as_str))
                .collect();
            let state = self.champions(scope)?;
            let since = state.reverted_at.unwrap_or(i64::MIN);
            let start = state.reverted_cut.unwrap_or(global_cut);
            let cut = |labels: &[&AuditLabel], eta: f64| -> Result<f64> {
                let train: Vec<Example> = labels
                    .iter()
                    .filter(|l| !held.contains(l.id.as_str()))
                    .map(|l| l.example)
                    .collect();
                let stream: Vec<Example> = labels
                    .iter()
                    .filter(|l| l.labelled_at > since)
                    .map(|l| l.example)
                    .collect();
                let mut config = recipe::Settings::new(global_cut);
                config.alpha = settings.alpha;
                config.delta = settings.delta;
                config.noise = settings.charge();
                config.eta = eta;
                recipe::run(
                    &Data {
                        train: &train,
                        holdout: &[],
                        stream: &stream,
                        global: &[],
                        unlabelled: &[],
                        queries_used: 0,
                        start,
                    },
                    Champion::shipped(global_cut),
                    &config,
                )
                .map(|out| out.candidate_cut)
                .map_err(|e| Error::Storage(format!("recipe {scope}: {e}")))
            };
            let champion_cut = cut(&mine, champion.eta)?;
            let challenger_cut = cut(&theirs, challenger.eta)?;
            let flips = mine
                .iter()
                .filter(|l| {
                    let e = l.example;
                    recipe::supported(e.score, e.shipped, champion_cut, global_cut)
                        != recipe::supported(e.score, e.shipped, challenger_cut, global_cut)
                })
                .map(|l| l.id.clone())
                .collect();
            plans.push(Plan {
                scope: scope.clone(),
                global_cut,
                champion_cut,
                challenger_cut,
                holdout: mine
                    .iter()
                    .filter(|l| held.contains(l.id.as_str()))
                    .map(|l| l.example)
                    .collect(),
                train: mine
                    .iter()
                    .filter(|l| !held.contains(l.id.as_str()))
                    .map(|l| l.example)
                    .collect(),
                holdout_id: holdout.as_ref().map(|h| h.0.clone()),
                queries: holdout.as_ref().map_or(0, |h| h.2),
                flips,
            });
        }
        Ok(plans)
    }

    fn claims_since(&self, since: i64) -> Result<i64> {
        self.read()
            .query_row(
                "SELECT count(*) FROM claims WHERE created_at > ?1",
                [since],
                |r| r.get(0),
            )
            .map_err(db)
    }

    pub(super) fn judge_recipe(&self, settings: &LearnSettings, now: i64) -> Result<Option<Value>> {
        let Some(staged) = self.recipes()?.into_iter().rfind(|a| a.status == SHADOW) else {
            return Ok(None);
        };
        let challenger: LoopRecipe =
            serde_json::from_value(staged.payload.get("knobs").cloned().unwrap_or(Value::Null))
                .map_err(|e| Error::Storage(format!("stored recipe: {e}")))?;
        let plans = self.plans(&challenger, settings, now)?;
        let claims = self.claims_since(staged.created_at)?;
        let shadowed = now.saturating_sub(staged.created_at) >= SHADOW_DAYS * DAY_MS
            || claims >= SHADOW_CLAIMS;
        let scopes: Vec<Value> = plans
            .iter()
            .map(|p| {
                json!({
                    "scope": p.scope, "champion_cut": p.champion_cut,
                    "challenger_cut": p.challenger_cut, "flips": p.flips.len(),
                })
            })
            .collect();
        if !shadowed {
            let flips: Vec<String> = plans.iter().flat_map(|p| p.flips.clone()).collect();
            if !flips.is_empty() {
                self.nominate_claims(&flips)?;
            }
            let detail = json!({
                "artefact": staged.id, "claims": claims, "scopes": scopes,
                "waiting_for": format!("{SHADOW_CLAIMS} claims or {SHADOW_DAYS} days"),
            });
            self.record_event(DEPLOYMENT, "recipe_shadow", &detail, now)?;
            return Ok(Some(detail));
        }
        let report = self.recipe_gates(&staged, &plans, settings, claims)?;
        if report["waiting"] == true {
            let detail = json!({
                "artefact": staged.id, "claims": claims, "scopes": scopes, "report": report,
                "waiting_for": "a holdout with queries left",
            });
            self.record_event(DEPLOYMENT, "recipe_shadow", &detail, now)?;
            return Ok(Some(detail));
        }
        let passed = report["passed"] == true;
        if passed {
            let replaced = self.champion_artefact(DEPLOYMENT, RECIPE)?.map(|a| a.id);
            let mut conn = self.write();
            let tx = conn.transaction().map_err(db)?;
            tx.execute(
                "UPDATE artefacts SET gate_report = ?2, parent_id = ?3 WHERE id = ?1",
                params![staged.id, to_json(&report), replaced],
            )
            .map_err(db)?;
            super::point_in(&tx, DEPLOYMENT, RECIPE, &staged.id, "retired", now)?;
            tx.commit().map_err(db)?;
        } else {
            self.write()
                .execute(
                    "UPDATE artefacts SET status = 'rejected', status_at = ?3, gate_report = ?2 WHERE id = ?1",
                    params![staged.id, to_json(&report), now],
                )
                .map_err(db)?;
        }
        let kind = if passed {
            "recipe_promoted"
        } else {
            "recipe_rejected"
        };
        let detail = json!({ "artefact": staged.id, "report": report, "scopes": scopes });
        self.record_event(DEPLOYMENT, kind, &detail, now)?;
        Ok(Some(detail))
    }

    fn recipe_gates(
        &self,
        staged: &StoredArtefact,
        plans: &[Plan],
        settings: &LearnSettings,
        claims: i64,
    ) -> Result<Value> {
        let moved: Vec<&Plan> = plans
            .iter()
            .filter(|p| (p.champion_cut - p.challenger_cut).abs() > EPSILON)
            .collect();
        let deployment_moved = moved.iter().filter(|p| p.scope == DEPLOYMENT).count();
        let h8 = staged.payload["evidence"]["h8"] == "pass";
        let mut gates = vec![
            gate(
                "G1_floors".into(),
                deployment_moved == 0,
                deployment_moved as f64,
                0.0,
            ),
            gate(
                "G4_labels_to_target".into(),
                h8,
                f64::from(u8::from(h8)),
                1.0,
            ),
            gate(
                "G5_shadow".into(),
                true,
                claims as f64,
                SHADOW_CLAIMS as f64,
            ),
        ];
        let early = gates.iter().all(|g| g["passed"] == true);
        let spent = moved.iter().any(|p| {
            !p.holdout.is_empty() && p.queries >= recipe::Settings::new(p.global_cut).query_budget
        });
        if early && spent {
            return Ok(json!({ "kind": RECIPE, "passed": false, "waiting": true, "gates": gates }));
        }
        for plan in moved.iter().filter(|_| early) {
            if plan.holdout.is_empty() {
                gates.push(gate(
                    format!("G2_ratchet holdout_missing {}", plan.scope),
                    false,
                    0.0,
                    0.0,
                ));
                continue;
            }
            let mut config = recipe::Settings::new(plan.global_cut);
            config.alpha = settings.alpha;
            config.delta = settings.delta;
            config.noise = settings.charge();
            config.seed = plan.holdout_id.as_deref().map_or(0, |h| {
                u64::from_str_radix(h.get(..16).unwrap_or("0"), 16).unwrap_or(0)
            });
            let report = recipe::gate_threshold(
                &Data {
                    train: &plan.train,
                    holdout: &plan.holdout,
                    stream: &[],
                    global: &[],
                    unlabelled: &[],
                    queries_used: plan.queries,
                    start: plan.global_cut,
                },
                plan.champion_cut,
                plan.challenger_cut,
                plan.queries,
                &config,
            )
            .map_err(|e| Error::Storage(format!("recipe {}: {e}", plan.scope)))?;
            if let Some(id) = &plan.holdout_id
                && report.query < config.query_budget
            {
                self.write()
                    .execute(
                        "UPDATE holdouts SET queries_used = ?2 WHERE id = ?1",
                        params![id, report.query + 1],
                    )
                    .map_err(db)?;
            }
            gates.extend(report.gates.iter().filter(|g| g.required).map(|g| {
                gate(
                    format!("{} {}", g.name, plan.scope),
                    g.passed,
                    g.value,
                    g.bound,
                )
            }));
        }
        let passed = gates.iter().all(|g| g["passed"] == true);
        Ok(json!({ "kind": RECIPE, "passed": passed, "gates": gates }))
    }

    pub(super) fn roll_back_recipe(&self, reports: &[LearnReport], now: i64) -> Result<()> {
        let alarmed: Vec<&str> = reports
            .iter()
            .filter(|r| r.rolled_back)
            .map(|r| r.scope.as_str())
            .collect();
        if alarmed.is_empty() {
            return Ok(());
        }
        let Some(current) = self.champion_artefact(DEPLOYMENT, RECIPE)? else {
            return Ok(());
        };
        match &current.parent_id {
            Some(parent) => {
                self.point_champion(DEPLOYMENT, RECIPE, parent, now)?;
            }
            None => {
                let conn = self.write();
                conn.execute(
                    "UPDATE artefacts SET status = 'rolled_back', status_at = ?2 WHERE id = ?1",
                    params![current.id, now],
                )
                .map_err(db)?;
                conn.execute(
                    "DELETE FROM champions WHERE scope = ?1 AND kind = ?2",
                    params![DEPLOYMENT, RECIPE],
                )
                .map_err(db)?;
            }
        }
        self.record_event(
            DEPLOYMENT,
            "recipe_rolled_back",
            &json!({ "artefact": current.id, "alarms": alarmed }),
            now,
        )
    }
}

fn same_labelling(a: &LoopRecipe, b: &LoopRecipe) -> bool {
    a.prior_strength == b.prior_strength
        && a.accept_threshold == b.accept_threshold
        && a.rereview == b.rereview
}

fn apply_labels(settings: &mut LabelSettings, recipe: &LoopRecipe, shipped: &LoopRecipe) {
    let stats = &mut settings.stats;
    if stats.fit.prior.strength == shipped.prior_strength {
        stats.fit.prior.strength = recipe.prior_strength;
    }
    if stats.threshold == shipped.accept_threshold {
        stats.threshold = recipe.accept_threshold;
    }
    if stats.rereview == shipped.rereview {
        stats.rereview = recipe.rereview;
    }
}

#[cfg(test)]
mod tests;
