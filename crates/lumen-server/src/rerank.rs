use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use lumen_core::config::PipelineConfig;
use lumen_core::pack::{PackItem, Source, pack_with};
use lumen_core::types::Hit;
use lumen_core::{Error, Result, now_ms};
use lumen_stats::gate::DEFAULT_QUERY_BUDGET;
use lumen_stats::rerank::{SWAP_P, Weights, closed_by_noise, delta, local_risk, order};
use lumen_store::{Exposure, LearnSettings, RerankCandidate, Store, TraceRecord, unit};
use lumen_verify::request::parse;
use lumen_verify::{Checker, Limits};
use serde_json::{Value, json};

use crate::engine::Engine;

const YEAR_MS: f64 = 365.0 * 86_400_000.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observe {
    pub seed: String,
    pub explore: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Swap {
    pub top: usize,
    pub swapped: bool,
}

pub(crate) fn base_of(hit: &Hit, rrf_k: f32) -> f64 {
    match hit.rerank_score {
        Some(s) => f64::from(s),
        None => f64::from(hit.fused_score) * f64::from(rrf_k + 1.0),
    }
}

pub(crate) fn features(
    store: &Store,
    index_id: &str,
    hits: &[Hit],
    now: i64,
) -> Result<Vec<Weights>> {
    let ids: Vec<String> = hits.iter().map(|h| h.chunk.id.clone()).collect();
    let support = store.chunk_support(&ids)?;
    let mut updated: HashMap<&str, i64> = HashMap::new();
    for h in hits {
        if !updated.contains_key(h.chunk.document_id.as_str())
            && let Some(d) = store.document(&h.chunk.document_id)?
        {
            updated.insert(&h.chunk.document_id, d.updated_at);
        }
    }
    let clusters: HashMap<u64, u16> = store
        .projection(index_id, None)?
        .map_or_else(HashMap::new, |p| {
            p.chunk_pks.into_iter().zip(p.assignment).collect()
        });
    let top_keyword = hits
        .iter()
        .filter_map(|h| h.keyword_score)
        .fold(0.0_f32, f32::max);
    let mut sizes: HashMap<u16, usize> = HashMap::new();
    for h in hits {
        if let Some(c) = clusters.get(&h.pk) {
            *sizes.entry(*c).or_default() += 1;
        }
    }
    Ok(hits
        .iter()
        .map(|h| {
            let (s, n) = support.get(&h.chunk.id).copied().unwrap_or((0, 0));
            let age = updated
                .get(h.chunk.document_id.as_str())
                .map_or(0.0, |t| (-((now - t).max(0) as f64) / YEAR_MS).exp());
            let affinity = clusters.get(&h.pk).map_or(0.0, |c| {
                (sizes[c] - 1) as f64 / hits.len().saturating_sub(1).max(1) as f64
            });
            [
                f64::from(h.dense_score.unwrap_or(0.0)),
                if top_keyword > 0.0 {
                    f64::from(h.keyword_score.unwrap_or(0.0) / top_keyword)
                } else {
                    0.0
                },
                1.0 / (1.0 + h.fused_rank as f64),
                f64::from(h.rerank_score.unwrap_or(0.0)),
                (s as f64 + 1.0) / (n as f64 + 2.0) - 0.5,
                age,
                affinity,
            ]
        })
        .collect())
}

pub(crate) fn apply(hits: &mut [Hit], x: &mut [Weights], w: &Weights, rrf_k: f32) {
    let reranked = hits.iter().take_while(|h| h.rerank_score.is_some()).count();
    let mut keyed: Vec<(f64, Hit, Weights)> = hits
        .iter()
        .zip(x.iter())
        .map(|(h, x)| (base_of(h, rrf_k) + delta(w, x), h.clone(), *x))
        .collect();
    let (head, tail) = keyed.split_at_mut(reranked);
    head.sort_by(|a, b| b.0.total_cmp(&a.0));
    tail.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (rank, ((slot, row), (_, mut hit, features))) in
        hits.iter_mut().zip(x.iter_mut()).zip(keyed).enumerate()
    {
        hit.rank = rank;
        *slot = hit;
        *row = features;
    }
}

pub(crate) fn explore(
    sources: &mut [Source],
    seed: &str,
    swappable: impl Fn(&Source, &Source) -> bool,
) -> Vec<Option<Swap>> {
    let mut out = vec![None; sources.len()];
    let offset = usize::from(unit("explore_offset", &[seed]) >= 0.5);
    let mut top = offset;
    while top + 1 < sources.len() {
        if swappable(&sources[top], &sources[top + 1]) {
            let swapped = unit("explore_swap", &[seed, &top.to_string()]) < SWAP_P;
            if swapped {
                sources.swap(top, top + 1);
            }
            out[top] = Some(Swap { top, swapped });
            out[top + 1] = Some(Swap { top, swapped });
        }
        top += 2;
    }
    for (i, s) in sources.iter_mut().enumerate() {
        s.tag = format!("S{}", i + 1);
    }
    out
}

pub(crate) fn exposures(
    hits: &[Hit],
    x: &[Weights],
    sources: &[Source],
    swaps: &[Option<Swap>],
    explored: bool,
    rrf_k: f32,
) -> Vec<Exposure> {
    let mut seen = HashSet::new();
    hits.iter()
        .zip(x)
        .filter(|(h, _)| seen.insert(h.chunk.id.clone()))
        .map(|(h, x)| {
            let at = sources
                .iter()
                .position(|s| s.chunk_ids.contains(&h.chunk.id));
            let swap = at.and_then(|i| swaps.get(i).copied().flatten());
            Exposure {
                chunk_id: h.chunk.id.clone(),
                document_id: h.chunk.document_id.clone(),
                start: h.chunk.start,
                end: h.chunk.end,
                source_tag: at.map(|i| sources[i].tag.clone()),
                position: at,
                base: base_of(h, rrf_k),
                x: *x,
                explored,
                pair: swap.map(|s| s.top),
                swapped: swap.is_some_and(|s| s.swapped),
            }
        })
        .collect()
}

fn replay_gate(candidate: &RerankCandidate) -> Value {
    let r = &candidate.replay;
    json!({
        "name": "replay_recall", "passed": r.passed, "relevant": r.relevant,
        "champion_found": r.champion_found, "candidate_found": r.candidate_found,
        "wins": r.wins, "losses": r.losses, "p": r.p,
    })
}

fn refused(name: &str) -> Value {
    json!({ "name": name, "passed": false })
}

fn repacked(
    trace: &TraceRecord,
    shown: &[Exposure],
    weights: &Weights,
    pipeline: &PipelineConfig,
) -> Vec<Source> {
    let candidates: Vec<_> = shown
        .iter()
        .map(|e| lumen_stats::rerank::Candidate {
            base: e.base,
            x: e.x,
            position: e.position,
            explored: false,
            pair: None,
            swapped: false,
        })
        .collect();
    let items: Vec<PackItem> = order(&candidates, weights)
        .into_iter()
        .filter_map(|i| trace.hits.iter().find(|h| h.chunk.id == shown[i].chunk_id))
        .map(|h| PackItem {
            chunk_id: h.chunk.id.clone(),
            document_id: h.chunk.document_id.clone(),
            revision: h.chunk.revision,
            ordinal: h.chunk.ordinal,
            start: h.chunk.start,
            end: h.chunk.end,
            text: h.chunk.text.clone(),
            tokens: h.chunk.tokens,
            score: h.rerank_score.or(h.dense_score).unwrap_or(h.fused_score),
        })
        .collect();
    pack_with(&items, &pipeline.pack, &trace.query)
}

async fn supported(
    engine: &Arc<Engine>,
    checker: &Arc<Checker>,
    claim: &str,
    sources: &[Source],
) -> Result<bool> {
    let passages: Vec<&str> = sources.iter().map(|s| s.text.as_str()).collect();
    if passages.is_empty() {
        return Ok(false);
    }
    let body = json!({ "format": lumen_verify::FORMAT, "answer": claim, "passages": passages });
    let limits = Limits::default();
    let request =
        parse(body.to_string().as_bytes(), &limits).map_err(|e| Error::Invalid(e.to_string()))?;
    let permit = engine
        .verify_permits
        .clone()
        .acquire_owned()
        .await
        .map_err(|e| Error::Storage(e.to_string()))?;
    let checker = checker.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        checker.check(&request, &limits)
    })
    .await
    .map_err(|e| Error::Storage(e.to_string()))?
    .map_err(|e| Error::Invalid(e.to_string()))?;
    let sentences = outcome.report.sentences;
    Ok(!sentences.is_empty()
        && sentences.iter().all(|s| {
            serde_json::to_value(s.verdict).is_ok_and(|v| v.as_str() == Some("supported"))
        }))
}

async fn end_to_end(
    engine: &Arc<Engine>,
    candidate: &RerankCandidate,
    noise: f64,
    alpha: f64,
) -> Result<Value> {
    let Some(held) = engine
        .store
        .take_holdout_query(&candidate.scope, DEFAULT_QUERY_BUDGET)?
    else {
        return Ok(refused("G3_holdout_missing_or_spent"));
    };
    let trusted: HashMap<String, bool> = engine.store.trusted_labels()?.into_iter().collect();
    let model = engine.config.pipeline.verify.model.clone();
    let (verifier, sha256) = engine.strict_verifier(&model).await?;
    let mut checker = Checker::new(verifier, sha256);
    checker.glossary = engine.config.glossary.clone();
    let checker = Arc::new(checker);
    let pipeline = engine.pipeline(None)?;
    let (mut errors, mut released, mut checked) = (0_u64, 0_u64, 0_u64);
    for id in held {
        let (Some(label), Some(claim)) = (trusted.get(&id).copied(), engine.store.claim(&id)?)
        else {
            continue;
        };
        let shown = engine.store.exposures(&claim.trace_id)?;
        let Some(trace) = engine.store.trace(&claim.trace_id)? else {
            continue;
        };
        if shown.is_empty() {
            continue;
        }
        let sources = repacked(&trace, &shown, &candidate.weights, &pipeline);
        checked += 1;
        if supported(engine, &checker, &claim.claim_text, &sources).await? {
            released += 1;
            errors += u64::from(!label);
        }
    }
    let risk =
        local_risk(errors, released, noise, alpha).map_err(|e| Error::Storage(e.to_string()))?;
    Ok(json!({
        "name": "G3_local_risk", "passed": risk.passed, "value": risk.upper, "bound": risk.alpha,
        "errors": errors, "released": released, "checked": checked,
    }))
}

pub async fn update(engine: &Arc<Engine>, settings: &LearnSettings) -> Result<Vec<Value>> {
    engine.store.refresh_chunk_support()?;
    let noise = engine.store.noise_charge(settings)?;
    let mut reports = Vec::new();
    for candidate in engine.store.rerank_candidates()? {
        let replay = replay_gate(&candidate);
        let risk = if !candidate.replay.passed {
            refused("G3_not_run")
        } else if closed_by_noise(noise, settings.alpha) {
            json!({ "name": "G3_noise_charge", "passed": false, "value": noise, "bound": settings.alpha })
        } else {
            end_to_end(engine, &candidate, noise, settings.alpha).await?
        };
        let passed = candidate.replay.passed && risk["passed"].as_bool() == Some(true);
        let report = json!({
            "kind": "reranker", "passed": passed, "train_pairs": candidate.train_pairs,
            "weights": candidate.weights, "gates": [replay, risk],
        });
        let now = now_ms();
        if passed {
            let id = engine
                .store
                .promote_artefact(&candidate.artefact(report.clone()), now)?;
            engine.store.record_event(
                &candidate.scope,
                "promoted",
                &json!({ "artefact": id, "kind": "reranker" }),
                now,
            )?;
        } else {
            engine
                .store
                .record_event(&candidate.scope, "reranker_rejected", &report, now)?;
        }
        reports.push(json!({ "scope": candidate.scope, "report": report }));
    }
    Ok(reports)
}
