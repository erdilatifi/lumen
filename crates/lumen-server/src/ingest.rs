use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions, TryLockError};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use lumen_core::config::PipelineConfig;
use lumen_core::events::AppEvent;
use lumen_core::traits::EmbedKind;
use lumen_core::types::{Chunk, Collection, DocKind, IndexStatus};
use lumen_core::{Result, content_hash};
use lumen_ingest::{Loaded, build_chunker};
use lumen_store::{DocumentChange, Job, KeywordIndex};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::engine::{EmbedderHandle, Engine, IndexHandle};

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
const FLUSH_CHUNKS: usize = 256;
const COMMIT_CHUNKS: usize = 50_000;
const PROGRESS_INTERVAL_MS: u128 = 300;

pub type Fetched = Arc<dyn Fn(usize, usize) + Send + Sync>;

struct Prepared {
    document_id: String,
    pks: Vec<u64>,
    texts: Vec<String>,
    hashes: Vec<String>,
}

struct Writing {
    _lock: File,
    keyword: Option<Arc<KeywordIndex>>,
}

impl Drop for Writing {
    fn drop(&mut self) {
        if let Some(keyword) = &self.keyword {
            keyword.release();
        }
    }
}

#[derive(Clone)]
pub(crate) struct TrackedJob {
    pub(crate) engine: Arc<Engine>,
    pub(crate) job: Job,
}

impl TrackedJob {
    pub(crate) fn set(&self, status: &str, progress: f64, message: &str) {
        let written = self
            .engine
            .store
            .update_job(&self.job.id, status, progress, Some(message));
        if written.is_ok()
            && let Some(job) = self.stored()
        {
            self.announce(&job);
        }
    }

    fn abandon(&self) {
        if self.engine.store.abandon_job(&self.job.id).is_ok()
            && let Some(job) = self.stored()
            && job.status == "interrupted"
        {
            self.announce(&job);
        }
    }

    pub(crate) fn put_back(&self, reason: &str) {
        let written = self.engine.store.put_back_background(&self.job.id, reason);
        if written.is_ok()
            && let Some(job) = self.stored()
        {
            self.announce(&job);
        }
    }

    fn stored(&self) -> Option<Job> {
        self.engine.store.job(&self.job.id).ok().flatten()
    }

    fn announce(&self, job: &Job) {
        self.engine.events.publish(AppEvent::Job {
            job_id: job.id.clone(),
            kind: job.kind.clone(),
            collection_id: job.collection_id.clone(),
            status: job.status.clone(),
            progress: job.progress,
        });
    }
}

struct Unfinished {
    store: Arc<lumen_store::Store>,
    job: Option<TrackedJob>,
    index: Option<String>,
    writing: Option<Writing>,
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if let Some(job) = &self.job {
            job.abandon();
        }
        if let Some(id) = &self.index {
            let _ = self.store.abandon_index(id);
        }
    }
}

struct JobProgress {
    job: TrackedJob,
    last: Mutex<Instant>,
}

impl JobProgress {
    fn report(&self, fraction: f64, message: &str) {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if last.elapsed().as_millis() > PROGRESS_INTERVAL_MS {
            *last = Instant::now();
            self.job.set("running", fraction, message);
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
            let tracked = TrackedJob {
                engine: engine.clone(),
                job: job.clone(),
            };
            tracked.announce(&job);
            let progress = Arc::new(JobProgress {
                job: tracked.clone(),
                last: Mutex::new(Instant::now()),
            });
            let fetch_progress = progress.clone();
            let sources = sources(Arc::new(move |done, total| {
                fetch_progress.report(0.0, &format!("fetching {done} of {total} pages"))
            }));
            let unfinished = Unfinished {
                store: engine.store.clone(),
                job: Some(tracked.clone()),
                index: None,
                writing: None,
            };
            tokio::spawn(async move {
                let _unfinished = unfinished;
                tracked.set("running", 0.0, "loading sources");
                let result = async {
                    let loaded = sources.await?;
                    engine
                        .ingest(&collection, loaded, &pipeline, |p, uri| {
                            progress.report(p, uri)
                        })
                        .await
                }
                .await;
                match result {
                    Ok(report) => tracked.set(
                        "succeeded",
                        1.0,
                        &serde_json::to_string(&report).unwrap_or_default(),
                    ),
                    Err(err) => tracked.set("failed", 0.0, &err.to_string()),
                }
            });
        }
        Ok((job, created))
    }

    pub async fn ingest(
        self: &Arc<Self>,
        collection: &Collection,
        loaded: Loaded,
        pipeline: &PipelineConfig,
        progress: impl Fn(f64, &str),
    ) -> Result<IngestReport> {
        let mut unfinished = Unfinished {
            store: self.store.clone(),
            job: None,
            index: None,
            writing: None,
        };
        let outcome = self
            .fill_index(collection, loaded, pipeline, progress, &mut unfinished)
            .await;
        if let (Err(_), Some(id)) = (&outcome, &unfinished.index) {
            self.store.set_index_status(id, IndexStatus::Failed)?;
            self.refresh_index(id).await?;
        }
        unfinished.index = None;
        outcome
    }

    async fn fill_index(
        self: &Arc<Self>,
        collection: &Collection,
        loaded: Loaded,
        pipeline: &PipelineConfig,
        progress: impl Fn(f64, &str),
        unfinished: &mut Unfinished,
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
        let writing = unfinished.writing.insert(Writing {
            _lock: self.lock_index(&info.id, &progress).await?,
            keyword: None,
        });
        self.store
            .set_index_status(&info.id, IndexStatus::Building)?;
        unfinished.index = Some(info.id.clone());
        let index = self.index(&info.id).await?;
        writing.keyword = Some(index.keyword.clone());
        let mut report = IngestReport {
            collection_id: collection.id.clone(),
            index_id: info.id.clone(),
            skipped: loaded.skipped,
            ..Default::default()
        };
        let total = loaded.total.max(1);
        let validity = loaded.validity;
        let dated = loaded.dated;
        let mut docs = loaded.docs;
        let mut pending: Vec<Prepared> = Vec::new();
        let (mut pending_chunks, mut uncommitted, mut flushed, mut read) = (0, 0, 0, 0);
        for i in 0.. {
            if self.store.collection_is_erased(&collection.id)? {
                return Err(lumen_core::Error::Conflict(
                    "the collection is being erased".into(),
                ));
            }
            let (next, rest) = tokio::task::spawn_blocking(move || (docs.next(), docs))
                .await
                .map_err(|e| lumen_core::Error::Io(std::io::Error::other(e)))?;
            docs = rest;
            let doc = match next {
                None => break,
                Some(Err(reason)) => {
                    report.skipped.push(reason);
                    continue;
                }
                Some(Ok(doc)) => doc,
            };
            progress(i as f64 / total as f64, &doc.uri);
            read = i + 1;
            report.documents += 1;
            let (document, change) = self.store.upsert_dated(
                &collection.id,
                &doc,
                dated.get(&doc.uri).unwrap_or(&validity),
            )?;
            match change {
                DocumentChange::Inserted => report.inserted += 1,
                DocumentChange::Updated => report.updated += 1,
                DocumentChange::Unchanged => report.unchanged += 1,
            }
            if doc.kind == DocKind::Code
                && !self.store.has_symbols(&document.id, document.revision)?
                && let Some(symbols) = lumen_ingest::symbols::document_symbols(&doc)
            {
                self.store
                    .put_symbols(&document.id, document.revision, &symbols)?;
            }
            if change == DocumentChange::Unchanged && self.is_indexed(&index, &document.id).await? {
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
            let texts: Vec<String> = chunks
                .iter()
                .map(|(_, c)| indexed_text(context, &document.uri, c))
                .collect();
            pending_chunks += chunks.len();
            pending.push(Prepared {
                document_id: document.id,
                pks: chunks.iter().map(|(pk, _)| *pk).collect(),
                hashes: texts.iter().map(|t| content_hash(t)).collect(),
                texts,
            });
            if pending_chunks >= FLUSH_CHUNKS {
                let span = (flushed as f64 / total as f64, read as f64 / total as f64);
                self.flush(
                    &embedder,
                    &index,
                    &mut pending,
                    &mut report,
                    span,
                    &progress,
                )
                .await?;
                flushed = read;
                uncommitted += pending_chunks;
                pending_chunks = 0;
            }
            if uncommitted >= COMMIT_CHUNKS {
                index.keyword.commit()?;
                uncommitted = 0;
            }
        }
        let span = (flushed as f64 / total as f64, read as f64 / total as f64);
        self.flush(
            &embedder,
            &index,
            &mut pending,
            &mut report,
            span,
            &progress,
        )
        .await?;
        if index.vector.lost_rows().await? > 0 {
            self.restore_vectors(
                collection,
                context,
                &embedder,
                &index,
                &mut report,
                &progress,
            )
            .await?;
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

    async fn restore_vectors(
        &self,
        collection: &Collection,
        context: bool,
        embedder: &EmbedderHandle,
        index: &IndexHandle,
        report: &mut IngestReport,
        progress: &impl Fn(f64, &str),
    ) -> Result<()> {
        let mut pending = Vec::new();
        let mut pending_chunks = 0;
        for document in self.store.documents(&collection.id)? {
            let chunks = self
                .store
                .chunks_for_document(&index.info.id, &document.id)?;
            let pks: Vec<u64> = chunks.iter().filter_map(|c| c.id.parse().ok()).collect();
            if index.vector.holds(&pks).await? {
                continue;
            }
            let texts: Vec<String> = chunks
                .iter()
                .map(|c| indexed_text(context, &document.uri, c))
                .collect();
            pending_chunks += chunks.len();
            pending.push(Prepared {
                document_id: document.id,
                pks,
                hashes: texts.iter().map(|t| content_hash(t)).collect(),
                texts,
            });
            if pending_chunks >= FLUSH_CHUNKS {
                self.flush(embedder, index, &mut pending, report, (1.0, 1.0), progress)
                    .await?;
                pending_chunks = 0;
            }
        }
        self.flush(embedder, index, &mut pending, report, (1.0, 1.0), progress)
            .await
    }

    async fn is_indexed(&self, index: &IndexHandle, document_id: &str) -> Result<bool> {
        let chunks = self.store.current_chunks(&index.info.id, document_id)?;
        let Some(&first) = chunks.first() else {
            return Ok(false);
        };
        Ok(index.keyword.has_chunk(first)? && index.vector.holds(&chunks).await?)
    }

    pub(crate) async fn lock_index(&self, id: &str, progress: &impl Fn(f64, &str)) -> Result<File> {
        let dir = self.config.index_dir(id);
        std::fs::create_dir_all(&dir)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("write.lock"))?;
        match lock.try_lock() {
            Ok(()) => Ok(lock),
            Err(TryLockError::WouldBlock) => {
                progress(0.0, "waiting for another indexing job on this collection");
                tokio::task::spawn_blocking(move || lock.lock().map(|()| lock))
                    .await
                    .map_err(|e| lumen_core::Error::Io(std::io::Error::other(e)))?
                    .map_err(lumen_core::Error::Io)
            }
            Err(TryLockError::Error(e)) => Err(e.into()),
        }
    }

    async fn flush(
        &self,
        embedder: &EmbedderHandle,
        index: &IndexHandle,
        pending: &mut Vec<Prepared>,
        report: &mut IngestReport,
        span: (f64, f64),
        progress: &impl Fn(f64, &str),
    ) -> Result<()> {
        let texts: Vec<&String> = pending.iter().flat_map(|p| &p.texts).collect();
        let hashes: Vec<String> = pending.iter().flat_map(|p| p.hashes.clone()).collect();
        let cached = self.store.cached_vectors(embedder.model.id(), &hashes)?;
        let mut seen = HashSet::new();
        let missing: Vec<usize> = (0..hashes.len())
            .filter(|&i| !cached.contains_key(&hashes[i]) && seen.insert(&hashes[i]))
            .collect();
        let mut fresh: Vec<(String, Vec<f32>)> = Vec::with_capacity(missing.len());
        for (n, group) in missing.chunks(EMBED_BATCH).enumerate() {
            let done = n * EMBED_BATCH;
            progress(
                span.0 + (span.1 - span.0) * done as f64 / missing.len() as f64,
                &format!("{} chunks embedded", report.embedded + done),
            );
            let batch: Vec<String> = group.iter().map(|&i| texts[i].clone()).collect();
            let model = embedder.model.clone();
            let vectors =
                tokio::task::spawn_blocking(move || model.embed(&batch, EmbedKind::Passage))
                    .await
                    .map_err(|e| lumen_core::Error::Model(e.to_string()))??;
            fresh.extend(group.iter().map(|&i| hashes[i].clone()).zip(vectors));
        }
        self.store.cache_vectors(embedder.model.id(), &fresh)?;
        report.embedded += fresh.len();
        report.embeddings_cached += hashes.len() - fresh.len();
        let lookup: HashMap<&str, &Vec<f32>> = cached
            .iter()
            .map(|(k, v)| (k.as_str(), v))
            .chain(fresh.iter().map(|(k, v)| (k.as_str(), v)))
            .collect();
        let items: Vec<(u64, Vec<f32>)> = pending
            .iter()
            .flat_map(|p| p.pks.iter().zip(&p.hashes))
            .filter_map(|(pk, h)| lookup.get(h.as_str()).map(|v| (*pk, (*v).clone())))
            .collect();
        index.vector.upsert(&items).await?;
        for p in pending.drain(..) {
            report.chunks += p.pks.len();
            let texts: Vec<(u64, String)> = p.pks.into_iter().zip(p.texts).collect();
            index.keyword.replace_document(&p.document_id, &texts)?;
        }
        Ok(())
    }
}

pub(crate) fn indexed_text(context: bool, uri: &str, chunk: &Chunk) -> String {
    match context {
        true => format!(
            "{uri}\n{}\n\n{}",
            chunk.heading_path.join(" > "),
            chunk.text
        ),
        false => chunk.text.clone(),
    }
}
