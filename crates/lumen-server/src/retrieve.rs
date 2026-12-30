use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use lumen_core::abstain::Signals;
use lumen_core::config::PipelineConfig;
use lumen_core::events::StageTimings;
use lumen_core::fusion::reciprocal_rank_fusion;
use lumen_core::pack::{PackItem, Source, pack_with};
use lumen_core::temporal::{TimeWord, Timeline, iso_time, parse_time, release_dates, time_word};
use lumen_core::text::{mentions, question_parts, specific_terms};
use lumen_core::traits::{EmbedKind, dot};
use lumen_core::types::{Chunk, Collection, Hit, IndexInfo};
use lumen_core::{Error, Result, content_hash, now_ms};
use lumen_store::Replay;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::engine::Engine;
use crate::ingest::indexed_text;
use crate::rerank::{self, Observe};

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct RetrieveRequest {
    pub collection: String,
    pub query: String,
    #[serde(default)]
    pub index_id: Option<String>,
    #[serde(default)]
    pub pipeline: Option<String>,
    #[serde(default)]
    pub k: Option<usize>,
    #[serde(default)]
    pub budget_tokens: Option<usize>,
    #[serde(default)]
    pub rerank: Option<bool>,
    #[serde(default)]
    pub dense: Option<bool>,
    #[serde(default)]
    pub keyword: Option<bool>,
    #[serde(default)]
    pub symbols: Option<bool>,
    #[serde(default)]
    pub as_of: Option<String>,
    #[serde(default)]
    pub temporal: Option<bool>,
    #[serde(skip)]
    pub project: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Retrieval {
    pub collection: Collection,
    pub index: IndexInfo,
    pub query: String,
    pub hits: Vec<Hit>,
    pub sources: Vec<Source>,
    pub signals: Signals,
    pub timings: StageTimings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_at: Option<String>,
    #[serde(skip)]
    pub chunks: HashMap<String, Chunk>,
    #[serde(skip)]
    pub exposures: Vec<lumen_store::Exposure>,
}

pub const MAX_QUERY_CHARS: usize = 2000;

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

impl Engine {
    pub fn effective_pipeline(&self, req: &RetrieveRequest) -> Result<PipelineConfig> {
        let mut p = self.pipeline(req.pipeline.as_deref())?;
        if let Some(k) = req.k {
            p.retrieval.fused_k = k.clamp(1, 100);
        }
        if let Some(b) = req.budget_tokens {
            p.pack.budget_tokens = b.clamp(64, 32_000);
        }
        if let Some(r) = req.rerank {
            p.rerank.enabled = r;
        }
        if let Some(d) = req.dense {
            p.retrieval.dense = d;
        }
        if let Some(k) = req.keyword {
            p.retrieval.keyword = k;
        }
        if let Some(s) = req.symbols {
            p.retrieval.symbols = s;
        }
        p.validate()?;
        Ok(p)
    }

    pub async fn retrieve(self: &Arc<Self>, req: &RetrieveRequest) -> Result<Retrieval> {
        self.retrieve_observed(req, None).await
    }

    pub async fn retrieve_observed(
        self: &Arc<Self>,
        req: &RetrieveRequest,
        observe: Option<&Observe>,
    ) -> Result<Retrieval> {
        let total = Instant::now();
        let query = req.query.trim();
        if query.is_empty() || query.chars().count() > MAX_QUERY_CHARS {
            return Err(Error::Invalid(format!(
                "query must be 1 to {MAX_QUERY_CHARS} characters"
            )));
        }
        let pipeline = self.effective_pipeline(req)?;
        let as_of = match &req.as_of {
            Some(text) => Some(parse_time(text).ok_or_else(|| {
                Error::Invalid(format!("as_of `{text}` is not a date such as 2024-06-30"))
            })?),
            None => None,
        };
        let collection = self.collection(&req.collection)?;
        let temporal = req.temporal.unwrap_or(true);
        let valid_at = match (as_of, temporal) {
            (None, true) => self.question_time(&collection.id, query)?,
            _ => None,
        };
        let index_id = match &req.index_id {
            Some(id) => id.clone(),
            None => self.default_index(&collection)?,
        };
        let index = self.index(&index_id).await?;
        if index.info.collection_id != collection.id {
            return Err(Error::Invalid("index does not belong to collection".into()));
        }
        let r = &pipeline.retrieval;
        let mut timings = StageTimings::default();

        let mut queries = vec![query.to_string()];
        if r.decompose {
            queries.extend(question_parts(query));
        }
        let dense_search = async {
            if !r.dense {
                return Ok::<_, Error>((Vec::new(), Vec::new(), 0.0, 0.0, 0.0));
            }
            let t = Instant::now();
            let embedder = self.embedder(&index.info.embedder).await?;
            let vectors = futures::future::try_join_all(
                queries.iter().map(|q| self.query_vector(&embedder, q)),
            )
            .await?;
            let embed_ms = ms(t);
            let queue_ms = vectors.iter().map(|v| v.1).fold(0.0, f64::max);
            let t = Instant::now();
            let mut lists = Vec::with_capacity(vectors.len());
            for (v, _) in &vectors {
                lists.push(index.vector.search(v, r.dense_k).await?);
            }
            let vectors = vectors.into_iter().map(|(v, _)| v).collect();
            Ok((lists, vectors, embed_ms, queue_ms, ms(t)))
        };
        let keyword_search = async {
            if !r.keyword {
                return Ok::<_, Error>((Vec::new(), 0.0));
            }
            let (keyword, qs, k) = (index.keyword.clone(), queries.clone(), r.keyword_k);
            let t = Instant::now();
            let lists = tokio::task::spawn_blocking(move || {
                qs.iter()
                    .map(|q| keyword.search(q, k))
                    .collect::<Result<Vec<_>>>()
            })
            .await
            .map_err(|e| Error::Storage(e.to_string()))??;
            Ok((lists, ms(t)))
        };
        let (dense_result, keyword_result) = tokio::join!(dense_search, keyword_search);
        let (mut dense_lists, query_vectors, embed_ms, embed_queue_ms, dense_ms) = dense_result?;
        let (mut keyword_lists, keyword_ms) = keyword_result?;
        self.require_filled(
            &index,
            r.dense,
            r.dense && dense_lists.iter().all(Vec::is_empty),
            r.keyword && keyword_lists.iter().all(Vec::is_empty),
        )
        .await?;
        timings.embed_ms = embed_ms;
        timings.embed_queue_ms = embed_queue_ms;
        timings.dense_ms = dense_ms;
        timings.keyword_ms = keyword_ms;

        let t = Instant::now();
        let replay = match as_of {
            Some(at) => self.store.replay(&index.info.id, &collection.id, at)?,
            None => Replay::default(),
        };
        if !replay.chunks.is_empty() {
            let texts = self.indexed_texts(&index.info, &replay.chunks)?;
            let pks = || replay.chunks.iter().map(|(pk, _)| *pk);
            if !dense_lists.is_empty() {
                let vectors = self.passage_vectors(&index.info.embedder, &texts).await?;
                for (list, q) in dense_lists.iter_mut().zip(&query_vectors) {
                    let scored = pks().zip(vectors.iter().map(|v| dot(v, q)));
                    merge(list, &replay.hidden, scored, r.dense_k);
                }
            }
            let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
            for (list, q) in keyword_lists.iter_mut().zip(&queries) {
                let scored = pks().zip(index.keyword.score_texts(q, &texts)?);
                merge(
                    list,
                    &replay.hidden,
                    scored.filter(|s| s.1 > 0.0),
                    r.keyword_k,
                );
            }
        }
        let lists_for = |i: usize| -> Vec<Vec<String>> {
            [dense_lists.get(i), keyword_lists.get(i)]
                .into_iter()
                .flatten()
                .filter(|l| !l.is_empty())
                .map(|l| l.iter().map(|(pk, _)| pk.to_string()).collect())
                .collect()
        };
        let fused = if queries.len() == 1 {
            reciprocal_rank_fusion(&lists_for(0), r.rrf_k)
        } else {
            let per_query: Vec<Vec<String>> = (0..queries.len())
                .map(|i| {
                    reciprocal_rank_fusion(&lists_for(i), r.rrf_k)
                        .into_iter()
                        .map(|(id, _)| id)
                        .collect()
                })
                .collect();
            reciprocal_rank_fusion(&per_query, r.rrf_k)
        };
        let timeline = match (temporal, valid_at) {
            (false, _) => Timeline::default(),
            (true, Some(at)) => Timeline::valid_at(&self.store.dated(&collection.id, None)?, at),
            (true, None) => Timeline::at(
                &self.store.dated(&collection.id, as_of)?,
                as_of.unwrap_or_else(now_ms),
            ),
        };
        let wide = if timeline.absent.is_empty() {
            r.fused_k
        } else {
            fused.len()
        };
        let pks: Vec<u64> = fused
            .iter()
            .take(wide)
            .filter_map(|(id, _)| id.parse().ok())
            .collect();
        let mut chunk_map = self.store.chunks_by_pks(&pks)?;
        chunk_map.extend(replay.chunks);
        let present = |id: &str| {
            id.parse::<u64>()
                .ok()
                .and_then(|pk| chunk_map.get(&pk))
                .is_some_and(|c| !timeline.absent.contains(&c.document_id))
        };
        let fused: Vec<(String, f32)> = fused
            .into_iter()
            .filter(|(id, _)| present(id))
            .take(r.fused_k)
            .collect();
        let best_rank = |lists: &[Vec<(u64, f32)>]| {
            let mut out: HashMap<u64, (usize, f32)> = HashMap::new();
            for list in lists {
                for (i, (pk, s)) in list.iter().enumerate() {
                    let e = out.entry(*pk).or_insert((i, *s));
                    if i < e.0 {
                        e.0 = i;
                    }
                    if *s > e.1 {
                        e.1 = *s;
                    }
                }
            }
            out
        };
        let dense_rank = best_rank(&dense_lists);
        let keyword_rank = best_rank(&keyword_lists);
        let mut titles: HashMap<String, (String, String)> = HashMap::new();
        let mut hits: Vec<Hit> = Vec::with_capacity(fused.len());
        for (fused_rank, (id, fused_score)) in fused.iter().enumerate() {
            let Ok(pk) = id.parse::<u64>() else { continue };
            let Some(chunk) = chunk_map.get(&pk).cloned() else {
                continue;
            };
            if !titles.contains_key(&chunk.document_id)
                && let Some(d) = self.store.document(&chunk.document_id)?
            {
                titles.insert(d.id.clone(), (d.uri, d.title));
            }
            let (uri, title) = titles.get(&chunk.document_id).cloned().unwrap_or_default();
            hits.push(Hit {
                pk,
                document_uri: uri,
                document_title: title,
                dense_rank: dense_rank.get(&pk).map(|x| x.0),
                dense_score: dense_rank.get(&pk).map(|x| x.1),
                keyword_rank: keyword_rank.get(&pk).map(|x| x.0),
                keyword_score: keyword_rank.get(&pk).map(|x| x.1),
                fused_rank,
                fused_score: *fused_score,
                rerank_score: None,
                rank: fused_rank,
                in_context: false,
                chunk,
            });
        }
        timings.fusion_ms = ms(t);

        if pipeline.rerank.enabled && !hits.is_empty() {
            let t = Instant::now();
            let reranker = self.reranker(&pipeline.rerank.model).await?;
            let n = pipeline.rerank.top_n.min(hits.len());
            let texts: Vec<String> = hits[..n].iter().map(|h| h.chunk.text.clone()).collect();
            let q = query.to_string();
            let spawned = Instant::now();
            let (scores, queue_ms) = tokio::task::spawn_blocking(move || {
                let waited = ms(spawned);
                lumen_models::take_lock_wait_ms();
                let scores = reranker.score(&q, &texts)?;
                Ok::<_, Error>((scores, waited + lumen_models::take_lock_wait_ms()))
            })
            .await
            .map_err(|e| Error::Model(e.to_string()))??;
            timings.rerank_queue_ms = queue_ms;
            for (h, s) in hits.iter_mut().zip(scores) {
                h.rerank_score = Some(s);
            }
            hits[..n].sort_by(|a, b| {
                b.rerank_score
                    .unwrap_or(0.0)
                    .total_cmp(&a.rerank_score.unwrap_or(0.0))
            });
            for (i, h) in hits.iter_mut().enumerate() {
                h.rank = i;
            }
            timings.rerank_ms = ms(t);
        }

        let rrf_k = r.rrf_k;
        let own = match &req.project {
            Some(project) if self.config.consolidation.project_ranking => {
                self.store.project_weights(project)?
            }
            _ => None,
        };
        let learned = match own {
            Some(weights) => Some(weights),
            None => self.store.champion_weights(&collection.id)?,
        };
        let mut features = Vec::new();
        if (learned.is_some() || observe.is_some()) && !hits.is_empty() {
            features = rerank::features(self, &index.info.id, &hits, now_ms())?;
        }
        if let Some(w) = learned
            && !hits.is_empty()
        {
            rerank::apply(&mut hits, &mut features, &w, rrf_k);
        }

        let stale: HashSet<String> = hits
            .iter()
            .filter(|h| timeline.stale(&h.chunk.document_id, &h.document_uri))
            .map(|h| h.chunk.document_id.clone())
            .collect();
        if !stale.is_empty() {
            if features.is_empty() {
                hits.sort_by_key(|h| stale.contains(&h.chunk.document_id));
            } else {
                let mut paired: Vec<_> = hits.drain(..).zip(features.drain(..)).collect();
                paired.sort_by_key(|p| stale.contains(&p.0.chunk.document_id));
                (hits, features) = paired.into_iter().unzip();
            }
            for (i, h) in hits.iter_mut().enumerate() {
                h.rank = i;
            }
        }

        let t = Instant::now();
        let items: Vec<PackItem> = hits
            .iter()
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
        let mut sources = pack_with(&items, &pipeline.pack, query);
        let mut chunks: HashMap<String, Chunk> = hits
            .iter()
            .map(|h| (h.chunk.id.clone(), h.chunk.clone()))
            .collect();
        if r.symbols {
            crate::symbols::expand(
                &self.store,
                &collection.id,
                &index.info.id,
                query,
                &mut sources,
                &mut chunks,
            )?;
        }
        let explored = observe.is_some_and(|o| o.explore);
        let swaps = match observe {
            Some(o) if o.explore => rerank::explore(&mut sources, &o.seed, |a, b| {
                stale.contains(&a.document_id) == stale.contains(&b.document_id)
            }),
            _ => vec![None; sources.len()],
        };
        let exposures = match observe {
            Some(_) => {
                rerank::exposures(&hits, &features, &sources, &swaps, &stale, explored, rrf_k)
            }
            None => Vec::new(),
        };
        let in_context: HashSet<&str> = sources
            .iter()
            .flat_map(|s| s.chunk_ids.iter().map(String::as_str))
            .collect();
        for h in hits.iter_mut() {
            h.in_context = in_context.contains(h.chunk.id.as_str());
        }
        timings.pack_ms = ms(t);

        let signals = signals(&hits);
        timings.total_ms = ms(total);
        for (stage, value) in [
            ("embed", timings.embed_ms),
            ("embed_queue", timings.embed_queue_ms),
            ("dense", timings.dense_ms),
            ("keyword", timings.keyword_ms),
            ("fusion", timings.fusion_ms),
            ("rerank", timings.rerank_ms),
            ("rerank_queue", timings.rerank_queue_ms),
            ("retrieve_total", timings.total_ms),
        ] {
            if value > 0.0 {
                self.metrics.observe(stage, value);
            }
        }
        Ok(Retrieval {
            collection,
            index: index.info.clone(),
            query: query.to_string(),
            hits,
            sources,
            signals,
            timings,
            stale: stale.into_iter().collect(),
            valid_at: valid_at.map(iso_time),
            chunks,
            exposures,
        })
    }

    pub(crate) fn question_time(&self, collection_id: &str, query: &str) -> Result<Option<i64>> {
        let Some(word) = time_word(query) else {
            return Ok(None);
        };
        let releases = match word {
            TimeWord::At(_) => Vec::new(),
            TimeWord::Release { .. } => self
                .store
                .release_notes(collection_id)?
                .iter()
                .flat_map(|text| release_dates(text))
                .collect(),
        };
        Ok(word.resolve(&releases))
    }
}

fn merge(
    list: &mut Vec<(u64, f32)>,
    hidden: &HashSet<u64>,
    replayed: impl Iterator<Item = (u64, f32)>,
    k: usize,
) {
    list.retain(|(pk, _)| !hidden.contains(pk));
    list.extend(replayed);
    list.sort_by(|a, b| b.1.total_cmp(&a.1));
    list.truncate(k);
}

impl Engine {
    fn indexed_texts(&self, index: &IndexInfo, chunks: &[(u64, Chunk)]) -> Result<Vec<String>> {
        let context = index.chunker.ends_with("+context");
        let mut uris: HashMap<&str, String> = HashMap::new();
        let mut texts = Vec::with_capacity(chunks.len());
        for (_, chunk) in chunks {
            if !uris.contains_key(chunk.document_id.as_str()) {
                let uri = self.store.document(&chunk.document_id)?.map(|d| d.uri);
                uris.insert(&chunk.document_id, uri.unwrap_or_default());
            }
            texts.push(indexed_text(
                context,
                &uris[chunk.document_id.as_str()],
                chunk,
            ));
        }
        Ok(texts)
    }

    async fn passage_vectors(&self, embedder: &str, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let embedder = self.embedder(embedder).await?;
        let model_id = embedder.model.id().to_string();
        let hashes: Vec<String> = texts.iter().map(|t| content_hash(t)).collect();
        let mut known = self.store.cached_vectors(&model_id, &hashes)?;
        let missing: Vec<usize> = (0..texts.len())
            .filter(|&i| !known.contains_key(&hashes[i]))
            .collect();
        if !missing.is_empty() {
            let batch: Vec<String> = missing.iter().map(|&i| texts[i].clone()).collect();
            let model = embedder.model.clone();
            let vectors =
                tokio::task::spawn_blocking(move || model.embed(&batch, EmbedKind::Passage))
                    .await
                    .map_err(|e| Error::Model(e.to_string()))??;
            let fresh: Vec<(String, Vec<f32>)> = missing
                .iter()
                .map(|&i| hashes[i].clone())
                .zip(vectors)
                .collect();
            self.store.cache_vectors(&model_id, &fresh)?;
            known.extend(fresh);
        }
        Ok(hashes
            .iter()
            .map(|h| known.get(h).cloned().unwrap_or_default())
            .collect())
    }
}

impl Engine {
    pub async fn unmentioned_term(&self, retrieval: &Retrieval) -> Result<Option<String>> {
        let terms = specific_terms(&retrieval.query);
        if terms.is_empty() {
            return Ok(None);
        }
        let seen: Vec<String> = retrieval
            .hits
            .iter()
            .map(|h| format!("{} {}", h.document_title, h.chunk.text).to_lowercase())
            .collect();
        let index = self.index(&retrieval.index.id).await?;
        for term in terms {
            if seen.iter().any(|t| mentions(t, &term)) {
                continue;
            }
            let (keyword, query) = (index.keyword.clone(), term.clone());
            let found = tokio::task::spawn_blocking(move || keyword.search(&query, 10))
                .await
                .map_err(|e| Error::Storage(e.to_string()))??;
            let pks: Vec<u64> = found.into_iter().map(|(pk, _)| pk).collect();
            let elsewhere = self
                .store
                .chunks_by_pks(&pks)?
                .values()
                .any(|c| mentions(&c.text.to_lowercase(), &term));
            if !elsewhere {
                return Ok(Some(term));
            }
        }
        Ok(None)
    }
}

pub fn signals(hits: &[Hit]) -> Signals {
    let mut scores: Vec<f32> = if hits.iter().any(|h| h.rerank_score.is_some()) {
        hits.iter().filter_map(|h| h.rerank_score).collect()
    } else {
        hits.iter().filter_map(|h| h.dense_score).collect()
    };
    scores.sort_by(|a, b| b.total_cmp(a));
    let top = scores
        .first()
        .copied()
        .unwrap_or(if hits.is_empty() { 0.0 } else { 0.5 });
    let gap = top - scores.get(1).copied().unwrap_or(top);
    Signals {
        top_score: top,
        gap,
        coverage: None,
        reader_margin: None,
    }
}
