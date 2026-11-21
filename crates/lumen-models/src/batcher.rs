use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lumen_core::traits::{EmbedKind, Embedder};
use lumen_core::{Error, Result};
use tokio::sync::oneshot;

struct Job {
    text: String,
    queued: Instant,
    reply: oneshot::Sender<Result<Queued>>,
}

pub struct Queued {
    pub vector: Vec<f32>,
    pub queue_ms: f64,
}

#[derive(Default)]
pub struct BatchStats {
    pub batches: AtomicU64,
    pub items: AtomicU64,
    pub pending: AtomicU64,
}

pub struct EmbedBatcher {
    tx: mpsc::Sender<Job>,
    pub stats: Arc<BatchStats>,
}

impl EmbedBatcher {
    pub fn new(embedder: Arc<dyn Embedder>, window: Duration, max_batch: usize) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let stats = Arc::new(BatchStats::default());
        let worker_stats = stats.clone();
        std::thread::Builder::new()
            .name("embed-batcher".into())
            .spawn(move || run(embedder, rx, window, max_batch, worker_stats))
            .expect("spawn embed batcher");
        Self { tx, stats }
    }

    pub async fn embed(&self, text: String) -> Result<Queued> {
        let (reply, rx) = oneshot::channel();
        self.stats.pending.fetch_add(1, Ordering::Relaxed);
        self.tx
            .send(Job {
                text,
                queued: Instant::now(),
                reply,
            })
            .map_err(|_| Error::Model("embed batcher stopped".into()))?;
        rx.await
            .map_err(|_| Error::Model("embed batcher dropped request".into()))?
    }
}

fn run(
    embedder: Arc<dyn Embedder>,
    rx: mpsc::Receiver<Job>,
    window: Duration,
    max_batch: usize,
    stats: Arc<BatchStats>,
) {
    while let Ok(first) = rx.recv() {
        let mut jobs = vec![first];
        while jobs.len() < max_batch {
            match rx.try_recv() {
                Ok(job) => jobs.push(job),
                Err(_) => break,
            }
        }
        if jobs.len() > 1 {
            let deadline = Instant::now() + window;
            while jobs.len() < max_batch {
                match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(job) => jobs.push(job),
                    Err(_) => break,
                }
            }
        }
        let texts: Vec<String> = jobs.iter().map(|j| j.text.clone()).collect();
        stats.batches.fetch_add(1, Ordering::Relaxed);
        stats.items.fetch_add(jobs.len() as u64, Ordering::Relaxed);
        stats
            .pending
            .fetch_sub(jobs.len() as u64, Ordering::Relaxed);
        let started = Instant::now();
        crate::take_lock_wait_ms();
        let embedded = embedder.embed(&texts, EmbedKind::Query);
        let lock_wait = crate::take_lock_wait_ms();
        match embedded {
            Ok(vectors) => {
                for (job, vector) in jobs.into_iter().zip(vectors) {
                    let waited = started.saturating_duration_since(job.queued);
                    let queue_ms = waited.as_secs_f64() * 1000.0 + lock_wait;
                    let _ = job.reply.send(Ok(Queued { vector, queue_ms }));
                }
            }
            Err(e) => {
                let message = e.to_string();
                for job in jobs {
                    let _ = job.reply.send(Err(Error::Model(message.clone())));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HashEmbedder;

    struct Slow(HashEmbedder);

    impl Embedder for Slow {
        fn id(&self) -> &str {
            self.0.id()
        }

        fn dim(&self) -> usize {
            self.0.dim()
        }

        fn embed(&self, texts: &[String], kind: EmbedKind) -> Result<Vec<Vec<f32>>> {
            std::thread::sleep(Duration::from_millis(50));
            self.0.embed(texts, kind)
        }
    }

    #[tokio::test]
    async fn concurrent_requests_share_batches() {
        let batcher = Arc::new(EmbedBatcher::new(
            Arc::new(Slow(HashEmbedder::new(64))),
            Duration::from_millis(20),
            32,
        ));
        let handles: Vec<_> = (0..16)
            .map(|i| {
                let b = batcher.clone();
                tokio::spawn(async move { b.embed(format!("query {i}")).await })
            })
            .collect();
        for h in handles {
            assert_eq!(h.await.unwrap().unwrap().vector.len(), 64);
        }
        assert!(batcher.stats.batches.load(Ordering::Relaxed) < 16);
        assert_eq!(batcher.stats.items.load(Ordering::Relaxed), 16);
    }

    #[tokio::test]
    async fn a_lone_request_does_not_wait_for_the_window() {
        let batcher =
            EmbedBatcher::new(Arc::new(HashEmbedder::new(64)), Duration::from_secs(5), 32);
        let started = Instant::now();
        let lone = batcher.embed("query".into()).await.unwrap();
        assert_eq!(lone.vector.len(), 64);
        assert!(lone.queue_ms < 1000.0);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[tokio::test]
    async fn a_request_behind_a_running_batch_reports_its_wait() {
        let batcher = Arc::new(EmbedBatcher::new(
            Arc::new(Slow(HashEmbedder::new(64))),
            Duration::from_millis(1),
            32,
        ));
        let first = {
            let b = batcher.clone();
            tokio::spawn(async move { b.embed("first".into()).await })
        };
        while batcher.stats.batches.load(Ordering::Relaxed) == 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let second = batcher.embed("second".into()).await.unwrap();
        first.await.unwrap().unwrap();
        assert_eq!(batcher.stats.batches.load(Ordering::Relaxed), 2);
        assert!(second.queue_ms >= 10.0, "{}", second.queue_ms);
    }
}
