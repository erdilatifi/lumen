use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use lumen_core::traits::Verifier;
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result, now_ms};
use lumen_models::BackendRecord;
use lumen_stats::adapter::{Held, gates, refused_by_noise};
use lumen_stats::gate::DEFAULT_QUERY_BUDGET;
use lumen_store::{Capped, InfluenceUnit, LearnSettings, ShadowTarget, Store};
use lumen_verify::claims::thresholds;
use serde_json::{Value, json};

use crate::engine::Engine;
use crate::serving;
use crate::shadow::load_candidate;

pub const GATE_REPORT: &str = "gate-report.json";

fn refused(name: &str, detail: &str) -> Value {
    json!({ "name": name, "passed": false, "detail": detail })
}

fn floors(report: &Value, target: &ShadowTarget) -> Value {
    let named = report["candidate_name"].as_str() == Some(target.backend.as_str());
    let pinned = report["onnx_sha256"].as_str() == Some(target.onnx_sha256.as_str());
    let passed = report["passed"].as_bool() == Some(true) && named && pinned;
    json!({
        "name": "G1_G2_floors", "passed": passed, "report_passed": report["passed"],
        "names_the_shadowed_backend": named, "pins_the_shadowed_weights": pinned,
    })
}

fn shadowed(store: &Store, now: i64) -> Result<Value> {
    let report = store.shadow_report(now)?;
    let passed = report.ready && report.candidate_right >= report.champion_right;
    Ok(json!({
        "name": "G5_shadow", "passed": passed, "scored": report.scored, "days": report.days,
        "flips": report.flips, "flips_labelled": report.flips_labelled,
        "candidate_right": report.candidate_right, "champion_right": report.champion_right,
    }))
}

fn supported(verifier: &dyn Verifier, claim: &str, premises: &[String]) -> Result<bool> {
    let best = verifier
        .entailment(claim, premises)?
        .into_iter()
        .map(f64::from)
        .reduce(f64::max)
        .ok_or_else(|| Error::Model("the verifier returned no score".into()))?;
    Ok(best >= f64::from(thresholds(verifier.id(), verifier.tuning()).supported))
}

fn score(
    store: &Store,
    ids: &[String],
    champion: &dyn Verifier,
    candidate: &dyn Verifier,
) -> Result<(Vec<Held>, Capped)> {
    let trusted: HashMap<String, bool> = store.trusted_labels()?.into_iter().collect();
    let labelled: Vec<&String> = ids.iter().filter(|id| trusted.contains_key(*id)).collect();
    let units: Vec<InfluenceUnit> = labelled.iter().map(|id| InfluenceUnit::one(id)).collect();
    let capped = store.influence_cap(&units)?;
    let mut rows = Vec::new();
    for (id, _) in labelled.into_iter().zip(&capped.keep).filter(|(_, k)| **k) {
        let (Some(label), Some(pending)) = (trusted.get(id).copied(), store.claim_premises(id)?)
        else {
            continue;
        };
        let Some(premises) = pending.premises else {
            continue;
        };
        rows.push(Held {
            label,
            champion: supported(champion, &pending.claim, &premises)?,
            candidate: supported(candidate, &pending.claim, &premises)?,
        });
    }
    Ok((rows, capped))
}

fn held_ids(store: &Store) -> Result<Vec<String>> {
    let mut ids = Vec::new();
    for holdout in store
        .holdouts()?
        .into_iter()
        .filter(|h| h.retired_at.is_none())
    {
        if let Some(read) = store.take_holdout_query(&holdout.scope, DEFAULT_QUERY_BUDGET)? {
            ids.extend(read.claims);
        }
    }
    ids.sort();
    ids.dedup();
    Ok(ids)
}

pub async fn evaluate(
    engine: &Arc<Engine>,
    settings: &LearnSettings,
    floor_report: &Value,
) -> Result<(bool, Vec<Value>)> {
    let store = &engine.store;
    let Some(target) = store.shadow_target()? else {
        return Err(Error::Invalid(
            "no adapter is in shadow: run `lumen learn shadow set <backend>` first".into(),
        ));
    };
    let mut gate = vec![floors(floor_report, &target), shadowed(store, now_ms())?];
    if gate.iter().any(|g| g["passed"] != true) {
        return Ok((false, gate));
    }
    if let Some((dir, record)) = larger_tier(engine, &target.backend) {
        let system = lumen_models::system();
        let probe = async {
            let candidate = load_candidate(engine, &target).await.ok()?;
            tokio::task::spawn_blocking(move || serving::probe(candidate.as_ref()))
                .await
                .ok()?
        };
        let check = serving::Check {
            record: &record,
            backend: &target.backend,
            dir: &dir,
            models_dir: &engine.config.models_dir,
            profile: system.profile,
            latency_budget_ms: system.settings.latency_budget_ms,
            floor_report: Some(floor_report),
        };
        if let Err(refusal) = check.run(probe).await {
            gate.push(refused("serving", refusal.code()));
            return Ok((false, gate));
        }
    }
    let noise = store.noise_charge(settings)?;
    if refused_by_noise(noise, settings.alpha) {
        gate.push(json!({ "name": "G3_noise_charge", "passed": false, "value": noise, "bound": settings.alpha }));
        return Ok((false, gate));
    }
    let ids = held_ids(store)?;
    if ids.is_empty() {
        gate.push(refused(
            "G3_holdout_missing_or_spent",
            "no active holdout with queries left",
        ));
        return Ok((false, gate));
    }
    let candidate = load_candidate(engine, &target).await?;
    let candidate = engine.bind_verifier(candidate, LlmPolicy::NoLlm).await?;
    let champion = engine
        .verifier(&engine.config.pipeline.verify.model, LlmPolicy::NoLlm)
        .await?;
    let (rows, capped) = {
        let (store, champion, candidate) = (store.clone(), champion.clone(), candidate.clone());
        tokio::task::spawn_blocking(move || {
            score(&store, &ids, champion.as_ref(), candidate.as_ref())
        })
        .await
        .map_err(|e| Error::Model(e.to_string()))??
    };
    let g = gates(&rows, noise, settings.alpha).map_err(|e| Error::Storage(e.to_string()))?;
    gate.push(json!({
        "name": "G3_local_risk", "passed": g.g3, "value": g.risk.upper, "bound": g.risk.alpha,
        "errors": g.risk.errors, "released": g.risk.released, "checked": g.checked,
        "labeller_cap": cap_report(&capped),
    }));
    gate.push(json!({
        "name": "G4_local_gain", "passed": g.g4, "wins": g.wins, "losses": g.losses, "p": g.p,
    }));
    Ok((g.passed(), gate))
}

pub fn cap_report(capped: &Capped) -> Value {
    json!({
        "limit": capped.limit, "labellers": capped.labellers,
        "dropped": capped.dropped, "max_share": capped.max_share,
    })
}

pub async fn promote(
    engine: &Arc<Engine>,
    settings: &LearnSettings,
    floor_report: &Value,
) -> Result<Value> {
    let (passed, gates) = evaluate(engine, settings, floor_report).await?;
    let now = now_ms();
    let report = json!({ "kind": "verifier", "passed": passed, "gates": gates });
    if !passed {
        engine
            .store
            .record_event("deployment", "adapter_rejected", &report, now)?;
        return Ok(report);
    }
    let record = shadowed_record(engine)?;
    let trained_on = record.as_ref().map(BackendRecord::trained_on).transpose()?;
    let id = engine
        .store
        .promote_adapter(report.clone(), trained_on.flatten(), now)?;
    engine.store.record_event(
        "deployment",
        "promoted",
        &json!({ "artefact": id, "kind": "verifier" }),
        now,
    )?;
    Ok(json!({ "kind": "verifier", "passed": true, "artefact": id, "gates": report["gates"] }))
}

fn shadowed_record(engine: &Engine) -> Result<Option<BackendRecord>> {
    engine
        .store
        .shadow_target()?
        .and_then(|t| lumen_models::backend_dir(&t.backend, &engine.config.models_dir))
        .map(|dir| BackendRecord::load(&dir))
        .transpose()
}

fn larger_tier(engine: &Engine, backend: &str) -> Option<(PathBuf, BackendRecord)> {
    let dir = lumen_models::backend_dir(backend, &engine.config.models_dir)?;
    let record = BackendRecord::load(&dir).ok()?;
    serving::needs_check(&record).then_some((dir, record))
}

pub async fn nightly(engine: &Arc<Engine>, settings: &LearnSettings) -> Result<Option<Value>> {
    let Some(target) = engine.store.shadow_target()? else {
        return Ok(None);
    };
    if !engine.store.shadow_report(now_ms())?.ready {
        return Ok(None);
    }
    let Some(dir) = lumen_models::backend_dir(&target.backend, &engine.config.models_dir) else {
        return Ok(None);
    };
    if larger_tier(engine, &target.backend).is_some() {
        return Ok(None);
    }
    let Ok(text) = std::fs::read_to_string(dir.join(GATE_REPORT)) else {
        return Ok(None);
    };
    let report: Value = serde_json::from_str(&text).map_err(|e| Error::Invalid(e.to_string()))?;
    promote(engine, settings, &report).await.map(Some)
}
