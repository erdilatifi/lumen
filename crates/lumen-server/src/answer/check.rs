use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use lumen_core::events::{ClaimCheck, QueryEvent, ReaderOutcome, Remembered};
use lumen_core::types::LlmPolicy;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::find::Run;
use super::ms;
use crate::engine::Engine;
use crate::repair::SentenceChecker;

pub(super) type Sentence = (usize, String, (usize, usize));
type TimedRead = Option<(Option<ReaderOutcome>, f64)>;
type VerifyModels = (
    Arc<dyn lumen_core::traits::Verifier>,
    Option<(Arc<dyn lumen_core::traits::Reranker>, f32)>,
);

#[derive(Default)]
struct Tally {
    claims: Mutex<Vec<ClaimCheck>>,
    remembered: Mutex<BTreeMap<usize, Remembered>>,
    relevance: Mutex<Option<f32>>,
    verify_ms: Mutex<(f64, f64)>,
    verify_failed: Mutex<Option<String>>,
    used_verifier: Mutex<Option<String>>,
    read: Mutex<TimedRead>,
}

pub(super) struct Checking {
    pub(super) feed: mpsc::UnboundedSender<Sentence>,
    pub(super) task: JoinHandle<Option<SentenceChecker>>,
    tally: Arc<Tally>,
}

pub(super) struct Checked {
    pub(super) checker: Option<SentenceChecker>,
    pub(super) claims: Vec<ClaimCheck>,
    pub(super) remembered: BTreeMap<usize, Remembered>,
    pub(super) relevance: Option<f32>,
    pub(super) verify_ms: f64,
    pub(super) verify_queue_ms: f64,
    pub(super) failed: Option<String>,
    pub(super) verifier: Option<String>,
    pub(super) reader: Option<ReaderOutcome>,
    pub(super) reader_ms: f64,
}

impl Checking {
    pub(super) async fn finish(self) -> Checked {
        let Checking { feed, task, tally } = self;
        drop(feed);
        let checker = task.await.ok().flatten();
        let (verify_ms, verify_queue_ms) =
            *tally.verify_ms.lock().unwrap_or_else(|e| e.into_inner());
        let failed = tally
            .verify_failed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let claims = std::mem::take(&mut *tally.claims.lock().unwrap_or_else(|e| e.into_inner()));
        let (reader, reader_ms) = tally
            .read
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .unwrap_or_default();
        let relevance = *tally.relevance.lock().unwrap_or_else(|e| e.into_inner());
        let verifier = tally
            .used_verifier
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let remembered =
            std::mem::take(&mut *tally.remembered.lock().unwrap_or_else(|e| e.into_inner()));
        Checked {
            checker,
            claims,
            remembered,
            relevance,
            verify_ms,
            verify_queue_ms,
            failed,
            verifier,
            reader,
            reader_ms,
        }
    }
}

impl Engine {
    pub(super) async fn start_checking(
        self: &Arc<Self>,
        run: &Run,
        policy: LlmPolicy,
        tx: &mpsc::Sender<QueryEvent>,
    ) -> Checking {
        let glossary = self.config.glossary.clone();
        let symbols = run.setup.pipeline.retrieval.symbols;
        let staged = run.setup.staged;
        let reader_task = run.setup.reader_id.clone().map(|id| {
            let engine = self.clone();
            let (query, sources) = (run.retrieval.query.clone(), run.retrieval.sources.clone());
            tokio::spawn(async move {
                let t = Instant::now();
                let read = engine.read_evidence(&id, &query, &sources).await;
                (read, ms(t))
            })
        });
        let verify_model = if run.setup.verify {
            Some(self.served_verifier(&run.setup.pipeline.verify.model).await)
        } else {
            None
        };
        let judge_model = run
            .setup
            .relevance_min
            .filter(|_| run.setup.verify)
            .map(|min| (run.setup.pipeline.relevance_model().to_string(), min));
        let tally: Arc<Tally> = Arc::default();
        let (feed, mut vrx) = mpsc::unbounded_channel::<Sentence>();
        let task = {
            let tx = tx.clone();
            let tally = tally.clone();
            let question = Arc::new(run.retrieval.query.clone());
            let sources = Arc::new(run.retrieval.sources.clone());
            let chunks = Arc::new(run.retrieval.chunks.clone());
            let stale = Arc::new(run.retrieval.stale.clone());
            let store = self.store.clone();
            let engine = self.clone();
            let collection = run.retrieval.collection.id.clone();
            let remembers = self.config.consolidation.serve_memory;
            tokio::spawn(async move {
                let models = engine
                    .verify_models(verify_model, judge_model, policy)
                    .await;
                let outcome = match reader_task {
                    Some(task) => task.await.ok(),
                    None => None,
                };
                let found = outcome.as_ref().and_then(|(r, _)| r.clone());
                *tally.read.lock().unwrap_or_else(|e| e.into_inner()) = outcome;
                let (verifier, judge) = match models {
                    Ok(Some(models)) => models,
                    Ok(None) => {
                        while vrx.recv().await.is_some() {}
                        return None;
                    }
                    Err(e) => {
                        let message = e.to_string();
                        *tally
                            .verify_failed
                            .lock()
                            .unwrap_or_else(|e| e.into_inner()) = Some(message.clone());
                        let _ = tx.send(QueryEvent::Error { message }).await;
                        while vrx.recv().await.is_some() {}
                        return None;
                    }
                };
                *tally
                    .used_verifier
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = Some(verifier.id().to_string());
                {
                    let (engine, id) = (engine.clone(), verifier.id().to_string());
                    tokio::spawn(async move { engine.model_hash(&id).await });
                }
                let checker = SentenceChecker {
                    verifier,
                    judge,
                    sources,
                    chunks,
                    stale,
                    question,
                    glossary,
                    store,
                    collection,
                    staged,
                    symbols,
                    remembers,
                };
                while let Some((index, sentence, offsets)) = vrx.recv().await {
                    let t = Instant::now();
                    let settled = {
                        let best = tally.relevance.lock().unwrap_or_else(|e| e.into_inner());
                        checker
                            .judge
                            .as_ref()
                            .is_some_and(|(_, min)| best.is_some_and(|b| b >= *min))
                    };
                    let (c, found) = (checker.clone(), found.clone());
                    let spawned = Instant::now();
                    let task = tokio::task::spawn_blocking(move || {
                        let waited = ms(spawned);
                        lumen_models::take_lock_wait_ms();
                        let checked = c.check(index, &sentence, offsets, !settled, found.as_ref());
                        (checked, waited + lumen_models::take_lock_wait_ms())
                    })
                    .await;
                    let outcome = match task {
                        Ok((Ok(checked), queue_ms)) => Ok((checked, queue_ms)),
                        Ok((Err(e), _)) => Err(e.to_string()),
                        Err(e) => Err(e.to_string()),
                    };
                    let ((result, score), queue_ms) = match outcome {
                        Ok(done) => done,
                        Err(e) => {
                            let message = format!("the checker failed: {e}");
                            tracing::warn!(error = %e, "the checker failed");
                            *tally
                                .verify_failed
                                .lock()
                                .unwrap_or_else(|e| e.into_inner()) = Some(message.clone());
                            let _ = tx.send(QueryEvent::Error { message }).await;
                            while vrx.recv().await.is_some() {}
                            return None;
                        }
                    };
                    {
                        let mut spent = tally.verify_ms.lock().unwrap_or_else(|e| e.into_inner());
                        spent.0 += ms(t);
                        spent.1 += queue_ms;
                    }
                    if let Some(score) = score {
                        let mut best = tally.relevance.lock().unwrap_or_else(|e| e.into_inner());
                        *best = Some(best.map_or(score, |b| b.max(score)));
                    }
                    if let Some(memory) = &result.memory {
                        tally
                            .remembered
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(result.sentence_index, memory.clone());
                    }
                    tally
                        .claims
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(result.claim.clone());
                    let _ = tx.send(QueryEvent::ClaimCheck(result)).await;
                }
                Some(checker)
            })
        };

        Checking { feed, task, tally }
    }

    async fn verify_models(
        &self,
        verify_model: Option<String>,
        judge_model: Option<(String, f32)>,
        policy: LlmPolicy,
    ) -> lumen_core::Result<Option<VerifyModels>> {
        let Some(id) = verify_model else {
            return Ok(None);
        };
        let verifier = self.verifier(&id, policy).await?;
        let judge = match judge_model {
            Some((id, min)) => Some((self.reranker(&id).await?, min)),
            None => None,
        };
        Ok(Some((verifier, judge)))
    }
}
