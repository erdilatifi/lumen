use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use lumen_core::traits::Verifier;
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result, now_ms};
use lumen_store::{ShadowOutcome, ShadowPending, ShadowScore, ShadowTarget, Store};
use lumen_verify::claims::thresholds;

use crate::consolidate::low_memory;
use crate::engine::Engine;

const CHECK_EVERY: Duration = Duration::from_secs(20);
const BATCH: usize = 16;
const QUIET_MS: i64 = 5_000;

fn top(verifier: &dyn Verifier, pending: &ShadowPending, premises: &[String]) -> Result<f64> {
    let scores = verifier.entailment(&pending.claim, premises)?;
    scores
        .into_iter()
        .map(f64::from)
        .reduce(f64::max)
        .ok_or_else(|| Error::Model("the verifier returned no score".into()))
}

fn supported(verifier: &dyn Verifier, score: f64) -> bool {
    score >= f64::from(thresholds(verifier.id(), verifier.tuning()).supported)
}

pub fn score_batch(
    store: &Store,
    target: &ShadowTarget,
    champion: &dyn Verifier,
    candidate: &dyn Verifier,
    limit: usize,
) -> Result<usize> {
    let pending = store.shadow_pending(target, champion.id(), limit)?;
    let mut rows = Vec::with_capacity(pending.len());
    for claim in &pending {
        let outcome = match &claim.premises {
            Some(premises) => {
                let champion_score = top(champion, claim, premises)?;
                let candidate_score = top(candidate, claim, premises)?;
                Some(ShadowOutcome {
                    champion_score,
                    candidate_score,
                    champion_supported: supported(champion, champion_score),
                    candidate_supported: supported(candidate, candidate_score),
                })
            }
            None => None,
        };
        rows.push(ShadowScore {
            claim_id: claim.claim_id.clone(),
            outcome,
        });
    }
    store.record_shadow(&target.artefact_id, &rows, now_ms())?;
    Ok(rows.len())
}

pub async fn load_candidate(engine: &Engine, target: &ShadowTarget) -> Result<Arc<dyn Verifier>> {
    let models = &engine.config.models_dir;
    let found = lumen_models::weights_sha256(&target.backend, models).await?;
    if found.as_deref() != Some(target.onnx_sha256.as_str()) {
        return Err(Error::Model(format!(
            "shadow backend '{}' does not match the pinned weights hash",
            target.backend
        )));
    }
    lumen_models::load_verifier(&target.backend, models).await
}

fn busy(engine: &Engine) -> bool {
    now_ms().saturating_sub(engine.last_request.load(Ordering::Relaxed)) < QUIET_MS
        || engine.store.heavy_work_running().unwrap_or(true)
        || lumen_models::on_battery()
        || low_memory(engine.config.consolidation.min_free_mb)
}

type Loaded = (ShadowTarget, Option<Arc<dyn Verifier>>);

pub async fn candidate_for<F, Fut>(
    loaded: &mut Option<Loaded>,
    target: &ShadowTarget,
    load: F,
) -> Result<Option<Arc<dyn Verifier>>>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<Arc<dyn Verifier>>>,
{
    if let Some((known, candidate)) = loaded.as_ref()
        && known == target
    {
        return Ok(candidate.clone());
    }
    *loaded = Some((target.clone(), None));
    let candidate = load().await?;
    *loaded = Some((target.clone(), Some(candidate.clone())));
    Ok(Some(candidate))
}

async fn tick(engine: &Arc<Engine>, loaded: &mut Option<Loaded>) -> Result<()> {
    let Some(target) = engine.store.shadow_target()? else {
        *loaded = None;
        return Ok(());
    };
    if busy(engine) {
        return Ok(());
    }
    let champion = match engine
        .verifier(&engine.config.pipeline.verify.model, LlmPolicy::NoLlm)
        .await
    {
        Err(Error::Policy(_) | Error::SpendingLimit(_)) => return Ok(()),
        champion => champion?,
    };
    if champion.id() == "lexical" {
        return Ok(());
    }
    let Some(candidate) =
        candidate_for(loaded, &target, || load_candidate(engine, &target)).await?
    else {
        return Ok(());
    };
    let candidate = match engine.bind_verifier(candidate, LlmPolicy::NoLlm).await {
        Err(Error::Policy(_) | Error::SpendingLimit(_)) => return Ok(()),
        candidate => candidate?,
    };
    loop {
        let (store, target, champion, candidate) = (
            engine.store.clone(),
            target.clone(),
            champion.clone(),
            candidate.clone(),
        );
        let scored = tokio::task::spawn_blocking(move || {
            score_batch(
                &store,
                &target,
                champion.as_ref(),
                candidate.as_ref(),
                BATCH,
            )
        })
        .await
        .map_err(|e| Error::Model(e.to_string()))??;
        if scored < BATCH || busy(engine) {
            return Ok(());
        }
    }
}

pub fn spawn(engine: Arc<Engine>) {
    tokio::spawn(async move {
        let mut loaded = None;
        loop {
            tokio::time::sleep(CHECK_EVERY).await;
            if let Err(error) = tick(&engine, &mut loaded).await {
                tracing::warn!(%error, "shadow scoring failed");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use lumen_core::events::StageTimings;
    use lumen_store::{ClaimDraft, ClaimEvidence, ClaimRecord, Sampling, TraceRecord};
    use serde_json::json;

    use super::*;

    struct Fixed(&'static str, f32);

    impl Verifier for Fixed {
        fn id(&self) -> &str {
            self.0
        }

        fn entailment(&self, _claim: &str, premises: &[String]) -> Result<Vec<f32>> {
            Ok(vec![self.1; premises.len()])
        }
    }

    #[test]
    fn the_candidate_is_scored_beside_the_champion_and_nothing_served_changes() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        store.set_shadow("cand", "abc", "base", None, 0).unwrap();
        let target = store.shadow_target().unwrap().unwrap();
        let trace: TraceRecord = serde_json::from_value(json!({
            "id": "t", "collection_id": null, "index_id": null, "kind": "verify",
            "origin": "api", "query": "", "answer": null, "abstained": false,
            "confidence": null, "coverage": null, "top_score": null, "generator": null,
            "timings": StageTimings::default(), "hits": [],
            "sources": [{"tag": "p1", "document_id": "d", "revision": 1, "chunk_ids": [],
                         "start": 0, "end": 14, "text": "Logs are kept.", "tokens": 0, "score": 0.0}],
            "claims": [], "abstain": null, "status": null, "shown_answer": null, "created_at": 1
        }))
        .unwrap();
        let claim = ClaimRecord::new(
            ClaimDraft {
                trace_id: "t".into(),
                collection_id: None,
                sentence_index: 0,
                claim_text: "Logs are kept.".into(),
                evidence: vec![ClaimEvidence::new("d", None, 0, 14, "Logs are kept.")],
                verdict: "supported".into(),
                score: 0.9,
                scores: json!({}),
                model_id: "m".into(),
                backend: "base".into(),
                probability: 0.9,
                disagreement: false,
                created_at: 1,
            },
            &Sampling::default(),
        );
        store
            .insert_trace_with_claims(&trace, std::slice::from_ref(&claim))
            .unwrap();
        let champion = Fixed("base", 0.9);
        let candidate = Fixed("cand", 0.1);
        assert_eq!(
            score_batch(&store, &target, &champion, &candidate, 8).unwrap(),
            1
        );
        let report = store.shadow_report(10).unwrap();
        assert_eq!((report.scored, report.flips), (1, 1));
        let after = store.claim(&claim.id).unwrap().unwrap();
        assert_eq!((after.verdict.as_str(), after.score), ("supported", 0.9));
        assert_eq!(after.scores, claim.scores);
        assert_eq!(after.active_p, 1.0);
        assert_eq!(
            score_batch(&store, &target, &champion, &candidate, 8).unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn a_candidate_that_fails_to_load_is_not_tried_again_until_the_pointer_changes() {
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let target = ShadowTarget {
            artefact_id: "a".into(),
            backend: "cand".into(),
            onnx_sha256: "abc".into(),
            since: 1,
        };
        let failing = || async {
            calls.fetch_add(1, Ordering::Relaxed);
            Err::<Arc<dyn Verifier>, _>(Error::Model("hash mismatch".into()))
        };
        let mut loaded = None;
        assert!(candidate_for(&mut loaded, &target, failing).await.is_err());
        for _ in 0..3 {
            assert!(
                candidate_for(&mut loaded, &target, failing)
                    .await
                    .unwrap()
                    .is_none()
            );
        }
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        let reset = ShadowTarget { since: 2, ..target };
        let working = || async {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok::<Arc<dyn Verifier>, Error>(Arc::new(Fixed("cand", 0.5)))
        };
        let first = candidate_for(&mut loaded, &reset, working).await.unwrap();
        let again = candidate_for(&mut loaded, &reset, working).await.unwrap();
        assert_eq!(first.unwrap().id(), "cand");
        assert!(again.is_some());
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }
}
