use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use lumen_core::traits::EmbedKind;
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result, now_ms};
use lumen_stats::memory::{Learner, allocate};
use lumen_store::{
    ContradictionPair, LabelSettings, LearnSettings, PROJECT_SIGNAL_LIMIT, Probe, RoutedCounts,
    scope_of,
};
use lumen_verify::Checker;
use lumen_verify::Limits;
use lumen_verify::request::parse;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;

use crate::background::{Machine, ThisMachine};
use crate::engine::Engine;
use crate::mutate::{entities_of, mutants, occurs_in};
use crate::night::{History, Quiet, STOPPED, Watch, occasion};
use crate::review::evidence_for;

pub const EVENT: &str = "consolidation";
pub const PROBE_KINDS: [&str; 1] = ["negation"];
const DEPLOYMENT: &str = "deployment";
const PROBE_LIMIT: usize = 50;
const NEAR_LIMIT: usize = 200;
const PROJECT_LIMIT: usize = 20;
const HOUR_MS: i64 = 3_600_000;
const CHECK_EVERY: Duration = Duration::from_secs(60);
const AFTER_FAILURE: Duration = Duration::from_secs(3600);
const CALIBRATION_GAIN: f64 = 0.0;
const LEASE: &str = "consolidation";
const LEASE_MS: i64 = 6 * HOUR_MS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Step {
    pub name: String,
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Consolidation {
    pub started_at: i64,
    pub steps: Vec<Step>,
    pub routed: RoutedCounts,
    pub allocated_to: Option<String>,
    pub contradictions: Vec<ContradictionPair>,
    pub probes: usize,
    pub probes_caught: Option<usize>,
}

struct Heavy<'a>(&'a AtomicBool);

impl<'a> Heavy<'a> {
    fn take(flag: &'a AtomicBool) -> Option<Self> {
        (!flag.swap(true, Ordering::AcqRel)).then_some(Self(flag))
    }
}

impl Drop for Heavy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub fn low_memory(min_free_mb: u64) -> bool {
    lumen_models::free_ram_mb().is_some_and(|free| free < min_free_mb)
}

pub type Halt<'a> = &'a (dyn Fn() -> Option<&'static str> + Send + Sync);

struct Run<'a> {
    engine: Arc<Engine>,
    report: Consolidation,
    halt: Halt<'a>,
    stopped: OnceLock<&'static str>,
}

impl Run<'_> {
    fn halted(&self) -> Option<&'static str> {
        if self.stopped.get().is_none()
            && let Some(reason) = (self.halt)()
        {
            let _ = self.stopped.set(reason);
        }
        self.stopped.get().copied()
    }

    fn may(&mut self, name: &str) -> bool {
        let reason = self.halted();
        if let Some(reason) = reason {
            self.push(name, STOPPED, reason);
        }
        reason.is_none()
    }

    fn push(&mut self, name: &str, status: &str, detail: impl Into<String>) {
        self.report.steps.push(Step {
            name: name.into(),
            status: status.into(),
            detail: detail.into(),
        });
    }

    fn outcome(&mut self, name: &str, result: Result<String>) {
        match result {
            Ok(detail) => self.push(name, "done", detail),
            Err(error) => self.push(name, "failed", error.to_string()),
        }
    }

    fn labels(&self) -> Result<String> {
        let report = self.engine.store.recompute_labels(&LabelSettings {
            enqueue: true,
            ..LabelSettings::default()
        })?;
        Ok(format!(
            "{} claims modelled, {} queued for review",
            report.labels.len(),
            report.enqueued
        ))
    }

    async fn rerank(&self) -> Result<String> {
        let reports = crate::rerank::update(&self.engine, &LearnSettings::default()).await?;
        let promoted = reports
            .iter()
            .filter(|r| r["report"]["passed"].as_bool() == Some(true))
            .count();
        Ok(format!(
            "{} re-rankers fitted, {promoted} promoted",
            reports.len()
        ))
    }

    fn calibration(&self) -> Result<String> {
        let reports = self
            .engine
            .store
            .learn(&LearnSettings::default(), now_ms())?;
        let promoted: usize = reports.iter().map(|r| r.promoted.len()).sum();
        let rolled_back = reports.iter().filter(|r| r.rolled_back).count();
        Ok(format!(
            "{} scopes refitted, {promoted} artefacts promoted, {rolled_back} rolled back",
            reports.len()
        ))
    }

    async fn near(&self) -> Result<String> {
        let id = self.engine.config.pipeline.embedder.clone();
        let store = &self.engine.store;
        let pending = store.near_pending(&id, NEAR_LIMIT)?;
        let mut added = 0;
        if !pending.is_empty() {
            let embedder = self.engine.embedder(&id).await?;
            for item in pending {
                if self.halted().is_some() {
                    break;
                }
                let Some(evidence) = evidence_for(&self.engine, &item.claim) else {
                    continue;
                };
                let text = format!("{}\n{}", item.claim.claim_text, evidence.quotes.join("\n"));
                let model = embedder.model.clone();
                let mut vectors =
                    tokio::task::spawn_blocking(move || model.embed(&[text], EmbedKind::Passage))
                        .await
                        .map_err(|e| Error::Storage(e.to_string()))??;
                if let Some(vector) = vectors.pop() {
                    store.put_near_vector(&item.claim.id, &id, &vector)?;
                    added += 1;
                }
            }
        }
        let total = store.refresh_near_features(&id)?;
        Ok(format!(
            "{added} pairs embedded, features refreshed for {total}"
        ))
    }

    fn allocation(&mut self) -> Result<String> {
        let routed = self.engine.store.routed_counts()?;
        let learners = [
            Learner {
                name: "calibration",
                available: true,
                gain_per_label: Some(CALIBRATION_GAIN),
                routed: routed.calibration,
            },
            Learner {
                name: "retrieval",
                available: false,
                gain_per_label: None,
                routed: routed.retrieval,
            },
            Learner {
                name: "checker",
                available: false,
                gain_per_label: None,
                routed: routed.checker,
            },
        ];
        let chosen = allocate(&learners).map(String::from);
        let detail = chosen.clone().map_or_else(
            || "no learner that exists here has a measured gain above zero".to_string(),
            |name| format!("the night's compute goes to {name}"),
        );
        self.report.routed = routed;
        self.report.allocated_to = chosen;
        Ok(detail)
    }

    fn contradictions(&mut self) -> Result<String> {
        let pairs = self.engine.store.contradictions()?;
        let claims: Vec<String> = pairs
            .iter()
            .filter(|p| !p.source_conflict)
            .flat_map(|p| [p.supported_claim.clone(), p.unsupported_claim.clone()])
            .collect();
        let queued = self.engine.store.nominate_claims(&claims)?;
        let conflicts = pairs.iter().filter(|p| p.source_conflict).count();
        let detail = format!(
            "{} pairs, {queued} claims queued for adjudication, {conflicts} source conflicts",
            pairs.len()
        );
        self.report.contradictions = pairs;
        Ok(detail)
    }

    fn projects(&self) -> Result<String> {
        let store = &self.engine.store;
        let mut looked = 0;
        let mut signals = 0;
        let mut cut = 0;
        for (workspace, project) in store.projects_to_look_at(PROJECT_LIMIT)? {
            if self.halted().is_some() {
                break;
            }
            let found = store.read_project_signals(&workspace, &project)?;
            if store.keep_project_signals(&workspace, &project, &found, now_ms())? {
                looked += 1;
                signals += found.signals.signals;
                cut += usize::from(found.signals.more);
            }
        }
        Ok(format!(
            "{looked} projects looked at, {signals} signals counted, {cut} with more than {PROJECT_SIGNAL_LIMIT}"
        ))
    }

    fn generate_probes(&self) -> Result<usize> {
        let store = &self.engine.store;
        let mut made = 0;
        for source in store.probe_sources(PROBE_LIMIT)? {
            let claim = source.claim;
            let Some(evidence) = evidence_for(&self.engine, &claim) else {
                store.probe_attempted(&claim.id, 0, now_ms())?;
                continue;
            };
            let mut kept = 0;
            let pool = entities_of(&claim.claim_text);
            let pick = u64::from_str_radix(claim.id.get(..8).unwrap_or("0"), 16).unwrap_or(0);
            for (text, kind, introduced) in mutants(&claim.claim_text, &pool, pick) {
                if !PROBE_KINDS.contains(&kind.name())
                    || evidence
                        .sources
                        .iter()
                        .any(|s| occurs_in(&introduced, &s.text) || occurs_in(&text, &s.text))
                {
                    continue;
                }
                let id = lumen_store::claim_hash(&format!("{}\0{text}", claim.id));
                kept += usize::from(store.insert_probe(&Probe {
                    id,
                    scope: scope_of(claim.collection_id.as_deref()),
                    claim_id: claim.id.clone(),
                    kind: kind.name().into(),
                    text,
                    model_id: None,
                    score: None,
                    created_at: now_ms(),
                })?);
            }
            store.probe_attempted(&claim.id, kept, now_ms())?;
            made += kept;
        }
        Ok(made)
    }

    async fn score_probes(&self) -> Result<usize> {
        let store = &self.engine.store;
        let model = self
            .engine
            .served_verifier(&self.engine.config.pipeline.verify.model)
            .await;
        let pending: Vec<Probe> = store
            .probes(None)?
            .into_iter()
            .filter(|p| p.model_id.as_deref() != Some(model.as_str()))
            .collect();
        let mut checkers: Vec<(LlmPolicy, Option<Arc<Checker>>)> = Vec::new();
        let mut taken = 0;
        let mut scored = 0;
        for probe in pending {
            if taken == PROBE_LIMIT || self.halted().is_some() {
                break;
            }
            let Some(claim) = store.claim(&probe.claim_id)? else {
                continue;
            };
            let policy = self
                .engine
                .collection_policy(claim.collection_id.as_deref())?;
            let checker = match checkers.iter().find(|(p, _)| *p == policy) {
                Some((_, checker)) => checker.clone(),
                None => {
                    let checker = match self.engine.strict_verifier(&model, policy).await {
                        Ok((verifier, sha256)) => {
                            let mut checker = Checker::new(verifier, sha256);
                            checker.glossary = self.engine.config.glossary.clone();
                            Some(Arc::new(checker))
                        }
                        Err(Error::Policy(_) | Error::SpendingLimit(_)) => None,
                        Err(e) => return Err(e),
                    };
                    checkers.push((policy, checker.clone()));
                    checker
                }
            };
            let Some(checker) = checker else {
                continue;
            };
            taken += 1;
            let Some(evidence) = evidence_for(&self.engine, &claim) else {
                continue;
            };
            let passages: Vec<&str> = evidence.sources.iter().map(|s| s.text.as_str()).collect();
            let body = json!({
                "format": lumen_verify::FORMAT,
                "answer": probe.text,
                "passages": passages,
            });
            let limits = Limits::default();
            let Ok(request) = parse(body.to_string().as_bytes(), &limits) else {
                continue;
            };
            let permit = self
                .engine
                .verify_permits
                .clone()
                .acquire_owned()
                .await
                .map_err(|e| Error::Storage(e.to_string()))?;
            let outcome = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                checker.check(&request, &limits)
            })
            .await
            .map_err(|e| Error::Storage(e.to_string()))?
            .map_err(|e| Error::Invalid(e.to_string()))?;
            let score = outcome
                .report
                .sentences
                .iter()
                .map(|s| s.score)
                .min_by(f64::total_cmp);
            if let Some(score) = score {
                store.score_probe(&probe.id, &model, score)?;
                scored += 1;
            }
        }
        Ok(scored)
    }

    async fn probes(&mut self) -> Result<String> {
        let made = self.generate_probes()?;
        let scored = self.score_probes().await?;
        self.report.probes = self.engine.store.probes(None)?.len();
        Ok(format!("{made} new probes, {scored} scored"))
    }

    async fn gates(&mut self) -> Result<String> {
        let store = &self.engine.store;
        let mut caught = 0;
        let mut total = 0;
        for status in store.learn_status(now_ms())?.scopes {
            let scores: Vec<f64> = store
                .probes(Some(&status.scope))?
                .iter()
                .filter_map(|p| p.score)
                .collect();
            total += scores.len();
            caught += lumen_stats::gate::probes_caught(&scores, status.cut);
        }
        self.report.probes_caught = (total > 0).then_some(caught);
        let probes = if total == 0 {
            "no scored probes yet".to_string()
        } else {
            format!("the champion cuts reject {caught} of {total} probes")
        };
        let adapter = match crate::promote::nightly(&self.engine, &LearnSettings::default()).await?
        {
            Some(report) if report["passed"] == true => "; the shadowed adapter was promoted",
            Some(_) => "; the shadowed adapter did not pass its gates",
            None => "",
        };
        Ok(format!("{probes}{adapter}"))
    }
}

pub async fn run(engine: Arc<Engine>, halt: Halt<'_>) -> Result<Option<Consolidation>> {
    let Some(_heavy) = Heavy::take(&engine.consolidating) else {
        return Ok(None);
    };
    let owner = lumen_store::new_id();
    let _alive = engine.store.hold(&owner);
    if engine.store.heavy_work_running()?
        || !engine.store.try_lease(LEASE, &owner, now_ms(), LEASE_MS)?
    {
        return Ok(None);
    }
    let result = steps(engine.clone(), halt).await;
    engine.store.release_lease(LEASE, &owner)?;
    result.map(Some)
}

async fn steps(engine: Arc<Engine>, halt: Halt<'_>) -> Result<Consolidation> {
    let mut run = Run {
        report: Consolidation {
            started_at: now_ms(),
            ..Consolidation::default()
        },
        engine,
        halt,
        stopped: OnceLock::new(),
    };
    if run.may("labels") {
        let result = run.labels();
        run.outcome("labels", result);
    }
    if run.may("calibration") {
        let result = run.calibration();
        run.outcome("calibration", result);
    }
    if run.may("replay") {
        run.push(
            "replay",
            "skipped",
            "the nightly job builds no training mix: `lumen-lab learn train` takes the rehearsal pack, and an adapter reaches serving only through `lumen learn promote-adapter` or a gate report beside it",
        );
    }
    if run.may("allocation") {
        let result = run.allocation();
        run.outcome("allocation", result);
    }
    if run.may("rerank") {
        let result = run.rerank().await;
        run.outcome("rerank", result);
    }
    if run.may("near_memory") {
        let result = run.near().await;
        run.outcome("near_memory", result);
    }
    if run.may("contradictions") {
        let result = run.contradictions();
        run.outcome("contradictions", result);
    }
    if run.may("projects") {
        let result = run.projects();
        run.outcome("projects", result);
    }
    if run.may("probes") {
        let result = run.probes().await;
        run.outcome("probes", result);
    }
    if run.may("gates") {
        let result = run.gates().await;
        run.outcome("gates", result);
    }
    let detail: Value =
        serde_json::to_value(&run.report).map_err(|e| Error::Storage(e.to_string()))?;
    run.engine
        .store
        .record_event(DEPLOYMENT, EVENT, &detail, now_ms())?;
    Ok(run.report)
}

fn history(engine: &Engine) -> Result<History> {
    let events = engine.store.learn_events(Some(DEPLOYMENT), 200)?;
    Ok(History::of(events.iter().filter(|e| e.kind == EVENT)))
}

async fn run_when_free(engine: &Arc<Engine>, started: i64) -> Result<()> {
    let config = engine.config.consolidation;
    let machine = ThisMachine;
    let now = now_ms();
    let quiet = Quiet {
        started,
        last_request: engine.last_request.load(Ordering::Relaxed),
        input_idle_ms: config.catch_up.then(|| machine.input_idle_ms()).flatten(),
    };
    let Some(occasion) = occasion(now, history(engine)?, &config, quiet) else {
        return Ok(());
    };
    let watch = Watch::new(engine, &machine, occasion, now);
    if watch.reason_to_stop(now).is_some() || engine.store.heavy_work_running()? {
        return Ok(());
    }
    run(engine.clone(), &|| watch.reason_to_stop(now_ms())).await?;
    Ok(())
}

pub fn spawn(engine: Arc<Engine>) {
    tokio::spawn(async move {
        let started = now_ms();
        let mut pause = CHECK_EVERY;
        loop {
            tokio::time::sleep(pause).await;
            pause = CHECK_EVERY;
            if let Err(error) = run_when_free(&engine, started).await {
                tracing::warn!(%error, "consolidation failed");
                pause = AFTER_FAILURE;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_heavy_job_runs_at_a_time() {
        let flag = AtomicBool::new(false);
        let first = Heavy::take(&flag).unwrap();
        assert!(Heavy::take(&flag).is_none());
        drop(first);
        assert!(Heavy::take(&flag).is_some());
    }
}
