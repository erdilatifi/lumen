use anyhow::{Context, Result};
use lumen_stats::calibrate::{Labelled, Platt};
use lumen_stats::recipe::{self, Champion, Data, Example, GateReport, Settings};
use lumen_stats::rerank::{self, Query, Weights};
use lumen_store::{LearnSettings, Store};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct SettingsIn {
    global_cut: f64,
    alpha: Option<f64>,
    delta: Option<f64>,
    noise: Option<f64>,
    eta: Option<f64>,
    gate_tightening: Option<bool>,
    threshold: Option<f64>,
    holdout_noise: Option<f64>,
    query_budget: Option<u32>,
    seed: Option<u64>,
}

#[derive(Deserialize)]
struct ChampionIn {
    cut: f64,
    certified: f64,
    alpha: f64,
    beta: f64,
}

#[derive(Deserialize)]
struct Call {
    settings: SettingsIn,
    champion: Option<ChampionIn>,
    #[serde(default)]
    queries_used: u32,
    start: Option<f64>,
    #[serde(default)]
    train: Vec<(f64, u8, u8)>,
    #[serde(default)]
    holdout: Vec<(f64, u8, u8)>,
    #[serde(default)]
    stream: Vec<(f64, u8, u8)>,
    #[serde(default)]
    global: Vec<(f64, u8)>,
    #[serde(default)]
    unlabelled: Vec<f64>,
    #[serde(default)]
    probes: Vec<f64>,
}

#[derive(Deserialize)]
struct Calls {
    calls: Vec<Call>,
}

fn examples(rows: &[(f64, u8, u8)]) -> Vec<Example> {
    rows.iter()
        .map(|&(score, shipped, label)| Example {
            score,
            shipped: shipped != 0,
            label: label != 0,
        })
        .collect()
}

fn settings(input: &SettingsIn) -> Settings {
    let mut s = Settings::new(input.global_cut);
    s.alpha = input.alpha.unwrap_or(s.alpha);
    s.delta = input.delta.unwrap_or(s.delta);
    s.noise = input.noise.unwrap_or(s.noise);
    s.eta = input.eta.unwrap_or(s.eta);
    s.gate_tightening = input.gate_tightening.unwrap_or(s.gate_tightening);
    s.threshold = input.threshold.unwrap_or(s.threshold);
    s.holdout_noise = input.holdout_noise.unwrap_or(s.holdout_noise);
    s.query_budget = input.query_budget.unwrap_or(s.query_budget);
    s.seed = input.seed.unwrap_or(s.seed);
    s
}

fn report(r: &GateReport) -> Value {
    json!({
        "kind": r.kind, "passed": r.passed, "holdout": r.holdout, "query": r.query,
        "gates": r.gates.iter().map(|g| json!({
            "name": g.name, "required": g.required, "passed": g.passed,
            "value": g.value, "bound": g.bound,
        })).collect::<Vec<_>>(),
    })
}

fn evaluate(call: &Call) -> Result<Value> {
    let config = settings(&call.settings);
    let champion = call.champion.as_ref().map_or_else(
        || Champion::shipped(config.global_cut),
        |c| Champion {
            cut: c.cut,
            certified: c.certified,
            platt: Platt {
                alpha: c.alpha,
                beta: c.beta,
            },
        },
    );
    let train = examples(&call.train);
    let holdout = examples(&call.holdout);
    let stream = examples(&call.stream);
    let global: Vec<Labelled> = call
        .global
        .iter()
        .map(|&(score, label)| Labelled {
            score,
            label: label != 0,
        })
        .collect();
    let data = Data {
        train: &train,
        holdout: &holdout,
        stream: &stream,
        global: &global,
        unlabelled: &call.unlabelled,
        queries_used: call.queries_used,
        start: call.start.unwrap_or(config.global_cut),
    };
    if !call.probes.is_empty() {
        let passed = call
            .probes
            .iter()
            .enumerate()
            .map(|(i, &cut)| {
                let query = call.queries_used + u32::try_from(i).unwrap_or(u32::MAX);
                recipe::gate_threshold(&data, champion.cut, cut, query, &config).map(|r| report(&r))
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        return Ok(json!({ "probes": passed }));
    }
    let out = recipe::run(&data, champion, &config)?;
    let pair = |p: Option<(f64, f64)>| p.map(|(lower, upper)| json!([lower, upper]));
    Ok(json!({
        "champion": {
            "cut": out.champion.cut, "certified": out.champion.certified,
            "alpha": out.champion.platt.alpha, "beta": out.champion.platt.beta,
        },
        "certified": out.certified,
        "candidate_cut": out.candidate_cut,
        "alarm": out.drift.alarm,
        "rolled_back": out.rolled_back,
        "promoted_cut": out.promoted_cut,
        "promoted_platt": out.promoted_platt,
        "queries_used": out.queries_used,
        "cut_report": out.cut_report.as_ref().map(report),
        "platt_report": out.platt_report.as_ref().map(report),
        "prevalence": out.prevalence,
        "interval": pair(out.interval),
        "risk_interval": pair(out.risk_interval),
    }))
}

pub fn calibrate(text: &str) -> Result<Value> {
    let input: Calls =
        serde_json::from_str(text).context("input is not valid JSON for `learn calibrate`")?;
    let results = input
        .calls
        .iter()
        .map(evaluate)
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({ "results": results }))
}

fn now() -> i64 {
    lumen_core::now_ms()
}

pub fn update(store: &Store) -> Result<Value> {
    store.recompute_labels(&lumen_store::LabelSettings::default())?;
    let reports = store.learn(&LearnSettings::default(), now())?;
    Ok(serde_json::to_value(reports)?)
}

pub fn status(store: &Store) -> Result<Value> {
    Ok(serde_json::to_value(store.learn_status(now())?)?)
}

#[derive(Deserialize)]
struct RerankCall {
    #[serde(default)]
    train: Vec<Query>,
    #[serde(default)]
    holdout: Vec<Query>,
    #[serde(default)]
    rank: Vec<Query>,
    #[serde(default)]
    champion: Weights,
    #[serde(default)]
    query: u32,
}

#[derive(Deserialize)]
struct RerankCalls {
    calls: Vec<RerankCall>,
}

pub fn rerank(text: &str) -> Result<Value> {
    let input: RerankCalls = serde_json::from_str(text)?;
    let mut results = Vec::with_capacity(input.calls.len());
    for call in input.calls {
        let propensity = rerank::propensities(&call.train);
        let pairs: Vec<_> = call
            .train
            .iter()
            .flat_map(|q| rerank::pairs(q, &propensity))
            .collect();
        let weights = rerank::train(&pairs, rerank::L2_PENALTY);
        let read = rerank::Read {
            query: call.query,
            seed: 0,
        };
        let replay = rerank::replay(&call.train, &call.holdout, &call.champion, &weights, read)?;
        let rankings: Vec<Vec<usize>> = call
            .rank
            .iter()
            .map(|q| rerank::order(&q.candidates, &weights))
            .collect();
        results.push(json!({
            "weights": weights,
            "propensities": propensity,
            "train_pairs": pairs.len(),
            "replay": replay,
            "rankings": rankings,
        }));
    }
    Ok(json!({ "results": results }))
}

#[derive(Deserialize)]
struct MemoryIn {
    entry: lumen_stats::memory::Entry,
    shipped_supported: bool,
    active_labellers: usize,
}

#[derive(Deserialize)]
struct MemoryCalls {
    #[serde(default)]
    entries: Vec<MemoryIn>,
    #[serde(default)]
    routes: Vec<lumen_stats::memory::Disagreement>,
    #[serde(default)]
    gates: Vec<Vec<bool>>,
}

#[derive(Deserialize)]
struct CapInput {
    items: Vec<lumen_stats::influence::Weighted>,
}

pub fn cap(text: &str) -> Result<Value> {
    let input: CapInput =
        serde_json::from_str(text).context("input is not valid JSON for `learn cap`")?;
    Ok(serde_json::to_value(lumen_stats::influence::cap(
        &input.items,
    ))?)
}

pub fn memory(text: &str) -> Result<Value> {
    let input: MemoryCalls =
        serde_json::from_str(text).context("input is not valid JSON for `learn memory`")?;
    let effects: Vec<_> = input
        .entries
        .iter()
        .map(|e| lumen_stats::memory::apply(&e.entry, e.shipped_supported, e.active_labellers))
        .collect();
    let routes: Vec<_> = input
        .routes
        .iter()
        .map(lumen_stats::memory::route)
        .collect();
    let gates: Vec<_> = input
        .gates
        .iter()
        .map(|g| lumen_stats::memory::gate(g))
        .collect();
    Ok(json!({ "entries": effects, "routes": routes, "gates": gates }))
}

pub fn artefacts(store: &Store) -> Result<Value> {
    Ok(json!({
        "artefacts": store.stored_artefacts()?,
        "events": store.learn_events(None, 100)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_keeps_every_labeller_within_a_quarter() {
        let mut items = Vec::new();
        for i in 0..60 {
            items.push(json!({ "weight": 1.0, "labellers": [0], "order": i as f64 }));
        }
        for i in 0..40 {
            items.push(json!({ "weight": 1.0, "labellers": [1 + i % 4], "order": i as f64 }));
        }
        let out = cap(&json!({ "items": items }).to_string()).unwrap();
        assert!(out["max_share"].as_f64().unwrap() <= 0.25 + 1e-9);
        assert_eq!(out["dropped"], 60 - 13);
        assert_eq!(out["labellers"], 5);
        assert!(cap("{}").is_err());
    }

    #[test]
    fn calibrate_runs_the_recipe_on_json() {
        let input = json!({ "calls": [{
            "settings": { "global_cut": 0.5 },
            "stream": [[0.9, 1, 0], [0.9, 1, 1]],
        }] });
        let out = calibrate(&input.to_string()).unwrap();
        assert!(out["results"][0]["champion"]["cut"].as_f64().unwrap() > 0.5);
        assert_eq!(out["results"][0]["rolled_back"], false);
        assert!(calibrate("{}").is_err());
    }
}
