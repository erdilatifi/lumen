use std::sync::{Arc, Mutex};
use std::time::Instant;

use lumen_core::config::PipelineConfig;
use lumen_core::traits::EmbedKind;
use lumen_core::types::{Chunk, Collection, IndexStatus, SourceDoc};
use lumen_core::{Result, content_hash};
use lumen_ingest::{Loaded, build_chunker};
use lumen_store::{DocumentChange, Job};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::engine::Engine;

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct IngestReport {
    pub collection_id: String,
    pub index_id: String,
    pub documents: usize,
    pub inserted: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub chunks: usize,
    pub embedded: usize,
    pub embeddings_cached: usize,
    pub elapsed_ms: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<String>,
}

const EMBED_BATCH: usize = 64;
const PROGRESS_INTERVAL_MS: u128 = 300;

pub type Fetched = Arc<dyn Fn(usize, usize) + Send + Sync>;

struct JobProgress {
    store: Arc<lumen_store::Store>,
    job_id: String,
    last: Mutex<Instant>,
}

impl JobProgress {
    fn report(&self, fraction: f64, message: &str) {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if last.elapsed().as_millis() > PROGRESS_INTERVAL_MS {
            *last = Instant::now();
            let _ = self
                .store
                .update_job(&self.job_id, "running", fraction, Some(message));
        }
    }
}

impl Engine {
    pub fn start_ingest<F>(
        self: &Arc<Self>,
        collection: Collection,
        pipeline: PipelineConfig,
        idempotency_key: Option<&str>,
        sources: impl FnOnce(Fetched) -> F,
    ) -> Result<(Job, bool)>
    where
        F: Future<Output = Result<Loaded>> + Send + 'static,
    {
        let (job, created) =
            self.store
                .create_job("ingest", Some(&collection.id), idempotency_key)?;
        if created {
            let engine = self.clone();
            let job_id = job.id.clone();
            let store = engine.store.clone();
            let progress = Arc::new(JobProgress {
                store: store.clone(),
                job_id: job_id.clone(),
                last: Mutex::new(Instant::now()),
            });
            let fetch_progress = progress.clone();
            let sources = sources(Arc::new(move |done, total| {
                fetch_progress.report(0.0, &format!("fetching {done} of {total} pages"))
            }));
            tokio::spawn(async move {
                let _ = store.update_job(&job_id, "running", 0.0, Some("loading sources"));
                let result = async {
                    let loaded = sources.await?;
                    let mut report = engine
                        .ingest(&collection, loaded.docs, &pipeline, |p, uri| {
                            progress.report(p, uri)
                        })
                        .await?;
                    report.skipped = loaded.skipped;
                    Ok::<_, lumen_core::Error>(report)
                }
                .await;
                let _ = match result {
                    Ok(report) => store.update_job(
                        &job_id,
                        "succeeded",
                        1.0,
                        Some(&serde_json::to_string(&report).unwrap_or_default()),
                    ),
                    Err(err) => store.update_job(&job_id, "failed", 0.0, Some(&err.to_string())),
                };
            });
        }
        Ok((job, created))
    }

    pub async fn ingest(
        self: &Arc<Self>,
        collection: &Collection,
        docs: Vec<SourceDoc>,
        pipeline: &PipelineConfig,
        progress: impl Fn(f64, &str),
    ) -> Result<IngestReport> {
        let started = Instant::now();
        let embedder = self.embedder(&pipeline.embedder).await?;
        let chunker = Arc::new(build_chunker(pipeline, embedder.model.clone()));
        let context = pipeline.chunker.context;
        let signature = match context {
            true => format!("{}+context", chunker.signature()),
            false => chunker.signature(),
        };
        let config = serde_json::to_value(pipeline).unwrap_or_default();
        let (info, _) = self.store.find_or_create_index(
            &collection.id,
            &signature,
            embedder.model.id(),
            &self.config.vector_backend,
            embedder.model.dim(),
            &config,
        )?;
        self.store
            .set_index_status(&info.id, IndexStatus::Building)?;
        let index = self.index(&info.id).await?;
        let mut report = IngestReport {
            collection_id: collection.id.clone(),
            index_id: info.id.clone(),
            documents: docs.len(),
            ..Default::default()
        };
        let total = docs.len().max(1);
        for (i, doc) in docs.into_iter().enumerate() {
            progress(i as f64 / total as f64, &doc.uri);
            let (document, change) = self.store.upsert_document(&collection.id, &doc)?;
            match change {
                DocumentChange::Inserted => report.inserted += 1,
                DocumentChange::Updated => report.updated += 1,
                DocumentChange::Unchanged => report.unchanged += 1,
            }
            if change == DocumentChange::Unchanged
                && self.store.has_chunks(&info.id, &document.id)?
            {
                continue;
            }
            let drafts = {
                let chunker = chunker.clone();
                tokio::task::spawn_blocking(move || chunker.chunk(&doc))
                    .await
                    .map_err(|e| lumen_core::Error::Model(e.to_string()))?
            };
            let (removed, chunks) = self.store.replace_chunks(&info.id, &document.id, &drafts)?;
            index.vector.delete(&removed).await?;
            let indexed: Vec<String> = chunks
                .iter()
                .map(|(_, c)| indexed_text(context, &document.uri, c))
                .collect();
            let hashes: Vec<String> = indexed.iter().map(|t| content_hash(t)).collect();
            let cached = self.store.cached_vectors(embedder.model.id(), &hashes)?;
            let missing: Vec<usize> = (0..chunks.len())
                .filter(|&i| !cached.contains_key(&hashes[i]))
                .collect();
            let mut fresh: Vec<(String, Vec<f32>)> = Vec::with_capacity(missing.len());
            for group in missing.chunks(EMBED_BATCH) {
                let texts: Vec<String> = group.iter().map(|&i| indexed[i].clone()).collect();
                let model = embedder.model.clone();
                let vectors =
                    tokio::task::spawn_blocking(move || model.embed(&texts, EmbedKind::Passage))
                        .await
                        .map_err(|e| lumen_core::Error::Model(e.to_string()))??;
                fresh.extend(group.iter().map(|&i| hashes[i].clone()).zip(vectors));
            }
            self.store.cache_vectors(embedder.model.id(), &fresh)?;
            report.embedded += fresh.len();
            report.embeddings_cached += chunks.len() - fresh.len();
            let lookup: std::collections::HashMap<&str, &Vec<f32>> = cached
                .iter()
                .map(|(k, v)| (k.as_str(), v))
                .chain(fresh.iter().map(|(k, v)| (k.as_str(), v)))
                .collect();
            let items: Vec<(u64, Vec<f32>)> = chunks
                .iter()
                .zip(&hashes)
                .filter_map(|((pk, _), h)| lookup.get(h.as_str()).map(|v| (*pk, (*v).clone())))
                .collect();
            index.vector.upsert(&items).await?;
            let texts: Vec<(u64, String)> = chunks
                .iter()
                .zip(indexed)
                .map(|((pk, _), text)| (*pk, text))
                .collect();
            index.keyword.replace_document(&document.id, &texts)?;
            report.chunks += chunks.len();
        }
        index.keyword.commit()?;
        self.store.set_index_status(&info.id, IndexStatus::Ready)?;
        self.refresh_index(&info.id).await?;
        if collection.default_index_id.is_none() {
            self.store.set_default_index(&collection.id, &info.id)?;
        }
        report.elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        progress(1.0, "done");
        Ok(report)
    }
}

fn indexed_text(context: bool, uri: &str, chunk: &Chunk) -> String {
    match context {
        true => format!(
            "{uri}\n{}\n\n{}",
            chunk.heading_path.join(" > "),
            chunk.text
        ),
        false => chunk.text.clone(),
    }
}
