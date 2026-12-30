use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use lumen_core::config::PipelineConfig;
use lumen_core::pack::{PackItem, Source, pack_with};
use lumen_core::types::Hit;
use lumen_core::types::{Chunk, Verdict};
use lumen_core::{Error, Result, now_ms};
use lumen_stats::gate::DEFAULT_QUERY_BUDGET;
use lumen_stats::rerank::{
    self, Candidate, Read, Replay, SWAP_P, Weights, closed_by_noise, local_risk, order,
};
use lumen_store::{
    Exposure, InfluenceUnit, LearnSettings, ProjectShadow, ProjectVerdict, RerankCandidate,
    RerankShadow, TraceRecord, project_scope, unit,
};
use serde_json::{Value, json};

use crate::engine::Engine;
use crate::promote::cap_report;
use crate::verify::{Evidence, check};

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

fn clusters(engine: &Engine, index_id: &str) -> Result<Arc<HashMap<u64, u16>>> {
    let Some(stamp) = engine.store.projection_stamp(index_id)? else {
        return Ok(Arc::new(HashMap::new()));
    };
    if let Some((at, map)) = engine
        .clusters
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(index_id)
        && *at == stamp
    {
        return Ok(map.clone());
    }
    let map: Arc<HashMap<u64, u16>> = Arc::new(
        engine
            .store
            .projection(index_id, Some(&stamp.0))?
            .map_or_else(HashMap::new, |p| {
                p.chunk_pks.into_iter().zip(p.assignment).collect()
            }),
    );
    engine
        .clusters
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(index_id.to_string(), (stamp, map.clone()));
    Ok(map)
}

pub(crate) fn features(
    engine: &Engine,
    index_id: &str,
    hits: &[Hit],
    now: i64,
) -> Result<Vec<Weights>> {
    let store = &engine.store;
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
    let clusters = clusters(engine, index_id)?;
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

pub(crate) fn tier(hit: &Hit, stale: bool) -> u8 {
    2 * u8::from(stale) + u8::from(hit.rerank_score.is_none())
}

pub(crate) fn apply(hits: &mut Vec<Hit>, x: &mut Vec<Weights>, w: &Weights, rrf_k: f32) {
    let candidates: Vec<Candidate> = hits
        .iter()
        .zip(x.iter())
        .map(|(h, x)| Candidate {
            base: base_of(h, rrf_k),
            x: *x,
            position: None,
            explored: false,
            pair: None,
            swapped: false,
            tier: tier(h, false),
        })
        .collect();
    let ranked = order(&candidates, w);
    let (old_hits, old_x) = (std::mem::take(hits), std::mem::take(x));
    for (rank, i) in ranked.into_iter().enumerate() {
        let mut hit = old_hits[i].clone();
        hit.rank = rank;
        hits.push(hit);
        x.push(old_x[i]);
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
    stale: &HashSet<String>,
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
                tier: tier(h, stale.contains(&h.chunk.document_id)),
            }
        })
        .collect()
}

fn replay_gate(r: &Replay) -> Value {
    json!({
        "name": "replay_order", "passed": r.passed, "queries": r.queries, "pairs": r.pairs,
        "wins": r.wins, "losses": r.losses, "gain": r.gain, "train_gain": r.train_gain,
        "holdout_gain": r.holdout_gain, "p": r.p,
        "relevant": r.relevant, "champion_found": r.champion_found, "candidate_found": r.candidate_found,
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
        .map(|e| Candidate {
            base: e.base,
            x: e.x,
            position: e.position,
            explored: false,
            pair: None,
            swapped: false,
            tier: e.tier,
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

struct Judge {
    engine: Arc<Engine>,
    model: String,
}

impl Judge {
    async fn open(engine: &Arc<Engine>) -> Result<Self> {
        let model = engine
            .served_verifier(&engine.config.pipeline.verify.model)
            .await;
        Ok(Self {
            engine: engine.clone(),
            model,
        })
    }

    async fn supported(
        &self,
        trace: &TraceRecord,
        claim: &str,
        sources: Vec<Source>,
    ) -> Result<Option<bool>> {
        let policy = self
            .engine
            .collection_policy(trace.collection_id.as_deref())?;
        let verifier = match self.engine.strict_verifier(&self.model, policy).await {
            Ok((verifier, _)) => verifier,
            Err(Error::Policy(_) | Error::SpendingLimit(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        if sources.is_empty() {
            return Ok(Some(false));
        }
        let chunks: HashMap<String, Chunk> = trace
            .hits
            .iter()
            .map(|h| (h.chunk.id.clone(), h.chunk.clone()))
            .collect();
        let permit = self
            .engine
            .verify_permits
            .clone()
            .acquire_owned()
            .await
            .map_err(|e| Error::Storage(e.to_string()))?;
        let glossary = self.engine.config.glossary.clone();
        let (question, claim) = (trace.query.clone(), claim.to_string());
        let checked = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let evidence = Evidence {
                question: &question,
                sources: &sources,
                chunks: &chunks,
            };
            check(
                verifier.as_ref(),
                0,
                &claim,
                (0, claim.len()),
                evidence,
                false,
            )
            .map(|checked| {
                lumen_verify::typed::apply(checked, &glossary, &lumen_verify::typed::SHIPPED)
            })
        })
        .await
        .map_err(|e| Error::Storage(e.to_string()))??;
        Ok(Some(checked.verdict == Verdict::Supported))
    }

    async fn release(
        &self,
        claim: &lumen_store::ClaimRecord,
        weights: &Weights,
        pipeline: &PipelineConfig,
    ) -> Result<Option<bool>> {
        let store = &self.engine.store;
        let shown = store.exposures(&claim.trace_id)?;
        let Some(trace) = store.trace(&claim.trace_id)? else {
            return Ok(None);
        };
        if shown.is_empty() {
            return Ok(None);
        }
        let sources = repacked(&trace, &shown, weights, pipeline);
        self.supported(&trace, &claim.claim_text, sources).await
    }
}

async fn end_to_end(
    engine: &Arc<Engine>,
    candidate: &RerankCandidate,
    held: &[String],
    noise: f64,
    alpha: f64,
) -> Result<Value> {
    let trusted: HashMap<String, bool> = engine.store.trusted_labels()?.into_iter().collect();
    let judge = Judge::open(engine).await?;
    let pipeline = engine.pipeline(None)?;
    let (mut errors, mut released, mut checked) = (0_u64, 0_u64, 0_u64);
    let labelled: Vec<&String> = held.iter().filter(|id| trusted.contains_key(*id)).collect();
    let units: Vec<InfluenceUnit> = labelled.iter().map(|id| InfluenceUnit::one(id)).collect();
    let capped = engine.store.influence_cap(&units)?;
    for (id, _) in labelled.into_iter().zip(&capped.keep).filter(|(_, k)| **k) {
        let (Some(label), Some(claim)) = (trusted.get(id).copied(), engine.store.claim(id)?) else {
            continue;
        };
        let Some(out) = judge.release(&claim, &candidate.weights, &pipeline).await? else {
            continue;
        };
        checked += 1;
        if out {
            released += 1;
            errors += u64::from(!label);
        }
    }
    let risk =
        local_risk(errors, released, noise, alpha).map_err(|e| Error::Storage(e.to_string()))?;
    Ok(json!({
        "name": "G3_local_risk", "passed": risk.passed, "value": risk.upper, "bound": risk.alpha,
        "errors": errors, "released": released, "checked": checked,
        "labeller_cap": cap_report(&capped),
    }))
}

async fn evaluate(
    engine: &Arc<Engine>,
    candidate: &RerankCandidate,
    settings: &LearnSettings,
    noise: f64,
    replayed: impl FnOnce(Read) -> Result<Replay>,
) -> Result<(bool, Vec<Value>)> {
    if closed_by_noise(noise, settings.alpha) {
        let gate = json!({ "name": "G3_noise_charge", "passed": false, "value": noise, "bound": settings.alpha });
        return Ok((false, vec![refused("replay_not_run"), gate]));
    }
    let Some(read) = engine
        .store
        .take_holdout_query(&candidate.scope, DEFAULT_QUERY_BUDGET)?
    else {
        return Ok((false, vec![refused("replay_holdout_missing_or_spent")]));
    };
    let replay = replayed(Read {
        query: read.query,
        seed: read.seed,
    })?;
    let first = replay_gate(&replay);
    if !replay.passed {
        return Ok((false, vec![first, refused("G3_not_run")]));
    }
    let risk = end_to_end(engine, candidate, &read.claims, noise, settings.alpha).await?;
    Ok((risk["passed"].as_bool() == Some(true), vec![first, risk]))
}

async fn live_check(engine: &Arc<Engine>, shadow: &RerankShadow) -> Result<(Option<bool>, Value)> {
    let scope = &shadow.artefact.scope;
    let queries = engine
        .store
        .live_rerank_queries(scope, shadow.artefact.status_at)?;
    let replay = rerank::replay(
        &[],
        &queries,
        &shadow.champion,
        &shadow.weights,
        Read { query: 0, seed: 0 },
    )
    .map_err(|e| Error::Storage(e.to_string()))?;
    let held =
        (replay.queries > 0).then_some(replay.holdout_gain >= 0.0 && replay.losses <= replay.wins);
    Ok((
        held,
        json!({
            "name": "G5_shadow", "passed": held, "answers": shadow.answers,
            "queries": replay.queries, "wins": replay.wins, "losses": replay.losses,
            "gain": replay.holdout_gain,
        }),
    ))
}

fn check_project_shadow(shadow: &ProjectShadow) -> Result<(Option<ProjectVerdict>, Value)> {
    let live = rerank::replay_groups(
        &[],
        &shadow.live,
        &shadow.weights,
        Read { query: 0, seed: 0 },
    )
    .map_err(|e| Error::Storage(e.to_string()))?;
    let held = (live.queries > 0).then(|| {
        live.holdout_gain >= 0.0
            && live.losses <= live.wins
            && rerank::no_group_worse(&shadow.live, &shadow.weights)
    });
    let verdict = held.map(|promote| ProjectVerdict {
        promote,
        score_before: rerank::mean_ordered_share(&shadow.live, None),
        score_after: rerank::mean_ordered_share(&shadow.live, Some(&shadow.weights)),
    });
    Ok((
        verdict,
        json!({
            "name": "G5_shadow", "passed": held, "answers": shadow.answers,
            "queries": live.queries, "wins": live.wins, "losses": live.losses,
            "gain": live.holdout_gain,
        }),
    ))
}

async fn update_projects(
    engine: &Arc<Engine>,
    settings: &LearnSettings,
    noise: f64,
    now: i64,
) -> Result<Vec<Value>> {
    let mut reports = Vec::new();
    for project in engine.store.ranked_projects()? {
        let scope = project_scope(&project);
        if let Some(shadow) = engine.store.project_shadow(&project)? {
            if !shadow.ready(now) {
                continue;
            }
            let (verdict, gate) = check_project_shadow(&shadow)?;
            let Some(verdict) = verdict else {
                continue;
            };
            let promoted = engine.store.finish_project_shadow(&shadow, verdict, now)?;
            reports.push(json!({ "scope": scope, "report": { "kind": "reranker", "passed": promoted, "gates": [gate] } }));
            continue;
        }
        let Some(found) = engine.store.project_candidate(&project, now)? else {
            continue;
        };
        let candidate = &found.candidate;
        let (passed, gates) = evaluate(engine, candidate, settings, noise, |read| {
            let mut replay =
                rerank::replay_groups(&found.train, &found.held, &candidate.weights, read)
                    .map_err(|e| Error::Storage(e.to_string()))?;
            replay.passed &= rerank::no_group_worse(&found.held, &candidate.weights);
            Ok(replay)
        })
        .await?;
        let mut report = json!({
            "kind": "reranker", "passed": passed, "train_pairs": candidate.train_pairs,
            "weights": candidate.weights, "gates": gates,
            "labeller_cap": { "train": cap_report(&candidate.train_cap), "held": cap_report(&candidate.held_cap) },
        });
        if passed {
            report["staged"] = json!(engine.store.stage_project_ranking(
                &found,
                report.clone(),
                now
            )?);
        }
        reports.push(json!({ "scope": scope, "report": report }));
    }
    Ok(reports)
}

pub async fn update(engine: &Arc<Engine>, settings: &LearnSettings) -> Result<Vec<Value>> {
    engine.store.refresh_chunk_support()?;
    let noise = engine.store.noise_charge(settings)?;
    let now = now_ms();
    let mut reports = Vec::new();
    for shadow in engine.store.reranker_shadows()? {
        if !shadow.ready(now) {
            continue;
        }
        let (verdict, gate) = live_check(engine, &shadow).await?;
        let Some(kept) = verdict else {
            continue;
        };
        if !engine.store.finish_reranker_shadow(&shadow, kept, now)? {
            continue;
        }
        let scope = &shadow.artefact.scope;
        engine.store.record_event(
            scope,
            if kept {
                "promoted"
            } else {
                "reranker_rejected"
            },
            &json!({ "artefact": shadow.artefact.id, "kind": "reranker", "gate": gate }),
            now,
        )?;
        reports.push(json!({ "scope": scope, "report": { "kind": "reranker", "passed": kept, "gates": [gate] } }));
    }
    let staged: HashSet<String> = engine
        .store
        .reranker_shadows()?
        .into_iter()
        .map(|s| s.artefact.scope)
        .collect();
    for candidate in engine.store.rerank_candidates(now)? {
        if staged.contains(&candidate.scope) {
            continue;
        }
        let (passed, gates) = evaluate(engine, &candidate, settings, noise, |read| {
            candidate.replay(read)
        })
        .await?;
        let mut report = json!({
            "kind": "reranker", "passed": passed, "train_pairs": candidate.train_pairs,
            "weights": candidate.weights, "gates": gates,
            "labeller_cap": { "train": cap_report(&candidate.train_cap), "held": cap_report(&candidate.held_cap) },
        });
        if passed {
            let id = engine
                .store
                .stage_reranker(&candidate, report.clone(), now)?;
            report["staged"] = json!(id.is_some());
            if let Some(id) = id {
                engine.store.record_event(
                    &candidate.scope,
                    "reranker_shadowing",
                    &json!({ "artefact": id, "kind": "reranker" }),
                    now,
                )?;
            }
        } else {
            engine
                .store
                .record_event(&candidate.scope, "reranker_rejected", &report, now)?;
        }
        reports.push(json!({ "scope": candidate.scope, "report": report }));
    }
    if engine.config.consolidation.project_ranking {
        reports.extend(update_projects(engine, settings, noise, now).await?);
    }
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::types::Chunk;

    fn hit(rank: usize, cross: Option<f32>) -> Hit {
        Hit {
            pk: rank as u64,
            chunk: Chunk {
                id: format!("c{rank}"),
                index_id: "i".into(),
                document_id: format!("d{rank}"),
                revision: 1,
                ordinal: 0,
                start: 0,
                end: 1,
                heading_path: Vec::new(),
                text: "x".into(),
                tokens: 1,
            },
            document_uri: format!("{rank}.md"),
            document_title: String::new(),
            dense_rank: Some(rank),
            dense_score: Some(0.5),
            keyword_rank: None,
            keyword_score: None,
            fused_rank: rank,
            fused_score: 0.1 - rank as f32 * 0.01,
            rerank_score: cross,
            rank,
            in_context: false,
        }
    }

    #[test]
    fn learned_weights_never_lift_an_unscored_hit_above_a_cross_encoder_scored_one() {
        let mut hits = vec![
            hit(0, Some(2.0)),
            hit(1, Some(1.0)),
            hit(2, None),
            hit(3, None),
        ];
        let mut x = vec![[0.0; 7]; 4];
        x[1][4] = 1.0;
        x[3][4] = 1.0;
        let mut w = [0.0; 7];
        w[4] = 100.0;
        apply(&mut hits, &mut x, &w, 60.0);
        let ids: Vec<&str> = hits.iter().map(|h| h.chunk.id.as_str()).collect();
        assert_eq!(ids, ["c1", "c0", "c3", "c2"]);
        assert!(hits.iter().enumerate().all(|(i, h)| h.rank == i));
        assert_eq!(x[0][4], 1.0);
        assert_eq!(tier(&hits[2], true), 3);
    }
}
