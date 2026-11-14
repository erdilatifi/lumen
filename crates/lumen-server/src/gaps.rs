use std::sync::Arc;

use lumen_core::Result;
use lumen_core::text::content_words;
use lumen_core::traits::{EmbedKind, dot, normalize};
use serde::Serialize;
use utoipa::ToSchema;

use crate::engine::Engine;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct GapCluster {
    pub label: String,
    pub terms: Vec<String>,
    pub size: usize,
    pub abstained: usize,
    pub examples: Vec<GapExample>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct GapExample {
    pub trace_id: String,
    pub query: String,
    pub abstained: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct GapReport {
    pub collection_id: String,
    pub weak_questions: usize,
    pub clusters: Vec<GapCluster>,
}

const SIMILARITY: f32 = 0.72;

impl Engine {
    pub async fn gaps(self: &Arc<Self>, collection_id: &str) -> Result<GapReport> {
        let collection = self.collection(collection_id)?;
        let weak = self.store.weak_traces(&collection.id, 0.5)?;
        let index_id = self.default_index(&collection).ok();
        let embedder_id = match index_id.and_then(|id| self.store.index(&id).ok().flatten()) {
            Some(info) => info.embedder,
            None => "hash-384".into(),
        };
        let embedder = self.embedder(&embedder_id).await?;
        let queries: Vec<String> = weak.iter().map(|w| w.1.clone()).collect();
        let model = embedder.model.clone();
        let vectors = tokio::task::spawn_blocking(move || model.embed(&queries, EmbedKind::Query))
            .await
            .map_err(|e| lumen_core::Error::Model(e.to_string()))??;
        let mut centroids: Vec<Vec<f32>> = Vec::new();
        let mut members: Vec<Vec<usize>> = Vec::new();
        for (i, v) in vectors.iter().enumerate() {
            let best = centroids
                .iter()
                .enumerate()
                .map(|(c, centroid)| (c, dot(v, centroid)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            match best {
                Some((c, s)) if s >= SIMILARITY => {
                    members[c].push(i);
                    let n = members[c].len() as f32;
                    centroids[c]
                        .iter_mut()
                        .zip(v)
                        .for_each(|(m, x)| *m = *m * (n - 1.0) / n + x / n);
                    normalize(&mut centroids[c]);
                }
                _ => {
                    centroids.push(v.clone());
                    members.push(vec![i]);
                }
            }
        }
        let mut clusters: Vec<GapCluster> = members
            .into_iter()
            .map(|idx| {
                let mut counts: std::collections::HashMap<String, usize> =
                    std::collections::HashMap::new();
                for &i in &idx {
                    let mut words = content_words(&weak[i].1);
                    words.sort();
                    words.dedup();
                    for w in words {
                        *counts.entry(w).or_default() += 1;
                    }
                }
                let mut terms: Vec<(usize, String)> =
                    counts.into_iter().map(|(w, n)| (n, w)).collect();
                terms.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                let terms: Vec<String> = terms.into_iter().take(4).map(|t| t.1).collect();
                GapCluster {
                    label: terms
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" · "),
                    terms,
                    size: idx.len(),
                    abstained: idx.iter().filter(|&&i| weak[i].2).count(),
                    examples: idx
                        .iter()
                        .take(5)
                        .map(|&i| GapExample {
                            trace_id: weak[i].0.clone(),
                            query: weak[i].1.clone(),
                            abstained: weak[i].2,
                        })
                        .collect(),
                }
            })
            .collect();
        clusters.sort_by_key(|c| std::cmp::Reverse(c.size));
        Ok(GapReport {
            collection_id: collection.id,
            weak_questions: weak.len(),
            clusters,
        })
    }
}
