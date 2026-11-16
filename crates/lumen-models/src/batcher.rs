use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lumen_core::traits::{EmbedKind, Embedder};
use lumen_core::{Error, Result};
use tokio::sync::oneshot;

struct Job {
    text: String,
    reply: oneshot::Sender<Result<Vec<f32>>>,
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

    pub async fn embed(&self, text: String) -> Result<Vec<f32>> {
        let (reply, rx) = oneshot::channel();
        self.stats.pending.fetch_add(1, Ordering::Relaxed);
        self.tx
            .send(Job { text, reply })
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
        match embedder.embed(&texts, EmbedKind::Query) {
            Ok(vectors) => {
                for (job, v) in jobs.into_iter().zip(vectors) {
                    let _ = job.reply.send(Ok(v));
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
            assert_eq!(h.await.unwrap().unwrap().len(), 64);
        }
        assert!(batcher.stats.batches.load(Ordering::Relaxed) < 16);
        assert_eq!(batcher.stats.items.load(Ordering::Relaxed), 16);
    }

    #[tokio::test]
    async fn a_lone_request_does_not_wait_for_the_window() {
        let batcher =
            EmbedBatcher::new(Arc::new(HashEmbedder::new(64)), Duration::from_secs(5), 32);
        let started = Instant::now();
        assert_eq!(batcher.embed("query".into()).await.unwrap().len(), 64);
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
