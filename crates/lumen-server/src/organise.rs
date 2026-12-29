use std::collections::HashMap;

use lumen_core::types::Collection;
use lumen_core::{Error, Result};
use serde::Serialize;
use utoipa::ToSchema;

use crate::engine::Engine;
use crate::projection::{MAX_POINTS, cluster_count, kmeans, label_clusters};

const NEAR_COPY: f32 = 0.97;
const FEWEST_FOR_TOPICS: usize = 4;
const ROUNDS: usize = 20;

#[derive(Debug, Serialize, ToSchema)]
pub struct Topic {
    pub label: String,
    pub documents: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Order {
    pub near_copies: Vec<Vec<String>>,
    pub topics: Vec<Topic>,
}

#[derive(Debug, Default)]
struct Read {
    vector: Vec<f32>,
    words: String,
}

impl Engine {
    pub async fn organise(&self, collection: &Collection) -> Result<Order> {
        if !std::env::var("LUMEN_ORGANISE").is_ok_and(|v| v == "1" || v == "true") {
            return Err(Error::NotFound("organising is switched off".into()));
        }
        let index = self.index(&self.default_index(collection)?).await?;
        let vectors = index.vector.vectors(MAX_POINTS).await?;
        let pks: Vec<u64> = vectors.iter().map(|(pk, _)| *pk).collect();
        let mut chunks: HashMap<u64, _> = self.store.chunks_by_pks(&pks)?.into_iter().collect();
        let mut documents: HashMap<String, Read> = HashMap::new();
        for (pk, vector) in vectors {
            let Some(chunk) = chunks.remove(&pk) else {
                continue;
            };
            let read = documents.entry(chunk.document_id).or_default();
            read.vector.resize(vector.len(), 0.0);
            read.vector
                .iter_mut()
                .zip(&vector)
                .for_each(|(a, b)| *a += b);
            read.words.push_str(&chunk.text);
            read.words.push(' ');
        }
        let mut named = Vec::with_capacity(documents.len());
        for document in self.store.documents(&collection.id)? {
            if let Some(read) = documents.remove(&document.id) {
                named.push((document.uri, read));
            }
        }
        tokio::task::spawn_blocking(move || order(named))
            .await
            .map_err(|e| Error::Model(e.to_string()))
    }
}

fn order(documents: Vec<(String, Read)>) -> Order {
    let (uris, read): (Vec<String>, Vec<Read>) = documents.into_iter().unzip();
    let (mut vectors, words): (Vec<Vec<f32>>, Vec<String>) =
        read.into_iter().map(|r| (r.vector, r.words)).unzip();
    for vector in &mut vectors {
        let length = vector
            .iter()
            .map(|x| x * x)
            .sum::<f32>()
            .sqrt()
            .max(f32::EPSILON);
        vector.iter_mut().for_each(|x| *x /= length);
    }
    let groups = copies(&vectors);
    let near_copies = groups
        .iter()
        .filter(|group| group.len() > 1)
        .map(|group| group.iter().map(|&i| uris[i].clone()).collect())
        .collect();
    let mut topics = Vec::new();
    if groups.len() >= FEWEST_FOR_TOPICS {
        let first: Vec<Vec<f32>> = groups.iter().map(|g| vectors[g[0]].clone()).collect();
        let texts: Vec<String> = groups.iter().map(|g| words[g[0]].clone()).collect();
        let assignment = kmeans(&first, cluster_count(first.len()), ROUNDS);
        let positions = vec![[0.0; 3]; first.len()];
        for cluster in label_clusters(&texts, &assignment, &positions) {
            let members = groups
                .iter()
                .zip(&assignment)
                .filter(|(_, c)| **c == cluster.id);
            topics.push(Topic {
                label: cluster.label,
                documents: members
                    .flat_map(|(group, _)| group.iter().map(|&i| uris[i].clone()))
                    .collect(),
            });
        }
    }
    Order {
        near_copies,
        topics,
    }
}

fn copies(vectors: &[Vec<f32>]) -> Vec<Vec<usize>> {
    let mut taken = vec![false; vectors.len()];
    let mut groups = Vec::new();
    for i in 0..vectors.len() {
        if taken[i] {
            continue;
        }
        let mut group = vec![i];
        for j in i + 1..vectors.len() {
            let alike: f32 = vectors[i].iter().zip(&vectors[j]).map(|(a, b)| a * b).sum();
            if !taken[j] && alike >= NEAR_COPY {
                taken[j] = true;
                group.push(j);
            }
        }
        groups.push(group);
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(uri: &str, vector: [f32; 3], words: &str) -> (String, Read) {
        let read = Read {
            vector: vector.to_vec(),
            words: words.into(),
        };
        (uri.into(), read)
    }

    #[test]
    fn near_copies_count_as_one_and_topics_keep_them_together() {
        let order = order(vec![
            document("a.md", [2.0, 0.0, 0.0], "harbour ferry timetable"),
            document("a copy.md", [1.0, 0.01, 0.0], "harbour ferry timetable"),
            document("b.md", [0.9, 0.44, 0.0], "harbour ferry ticket"),
            document("c.md", [0.0, 0.0, 1.0], "orchard apple harvest"),
            document("d.md", [0.0, 0.44, 0.9], "orchard apple pruning"),
        ]);

        assert_eq!(order.near_copies, [["a.md", "a copy.md"]]);
        let topic = order
            .topics
            .iter()
            .find(|t| t.documents.iter().any(|d| d == "a.md"))
            .unwrap();
        assert!(topic.documents.iter().any(|d| d == "a copy.md"));
        assert!(!topic.documents.iter().any(|d| d == "c.md"));
        let all: usize = order.topics.iter().map(|t| t.documents.len()).sum();
        assert_eq!(all, 5);
    }
}
