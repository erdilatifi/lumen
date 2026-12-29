use std::collections::HashMap;

use lumen_core::pack::Source;
use lumen_core::types::{Chunk, Collection};
use lumen_core::{Error, Result};
use lumen_verify::claims::{answer_sentences, contradiction_cited};
use serde::Serialize;
use utoipa::ToSchema;

use crate::engine::Engine;
use crate::projection::{MAX_POINTS, cluster_count, kmeans, label_clusters};

const NEAR_COPY: f32 = 0.97;
const FEWEST_FOR_TOPICS: usize = 4;
const ROUNDS: usize = 20;
const RELATED: f32 = 0.8;
const MOST_PAIRS: usize = 200;
const MOST_CHUNKS: usize = 40;
const MOST_DISAGREEMENTS: usize = 20;

#[derive(Debug, Serialize, ToSchema)]
pub struct Topic {
    pub label: String,
    pub documents: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Statement {
    pub document: String,
    pub text: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Disagreement {
    pub first: Statement,
    pub second: Statement,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Order {
    pub near_copies: Vec<Vec<String>>,
    pub topics: Vec<Topic>,
    pub disagreements: Vec<Disagreement>,
}

#[derive(Debug, Default)]
struct Read {
    vector: Vec<f32>,
    chunks: Vec<Chunk>,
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
            read.chunks.push(chunk);
        }
        let mut named = Vec::with_capacity(documents.len());
        for document in self.store.documents(&collection.id)? {
            if let Some(mut read) = documents.remove(&document.id) {
                read.chunks.sort_by_key(|chunk| chunk.ordinal);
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
    let (mut vectors, chunks): (Vec<Vec<f32>>, Vec<Vec<Chunk>>) =
        read.into_iter().map(|r| (r.vector, r.chunks)).unzip();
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
        let texts: Vec<String> = groups.iter().map(|g| words(&chunks[g[0]])).collect();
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
        disagreements: disagreements(&uris, &vectors, &chunks),
    }
}

fn words(chunks: &[Chunk]) -> String {
    chunks
        .iter()
        .map(|chunk| chunk.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn alike(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn disagreements(
    uris: &[String],
    vectors: &[Vec<f32>],
    chunks: &[Vec<Chunk>],
) -> Vec<Disagreement> {
    let mut related: Vec<(f32, usize, usize)> = (0..vectors.len())
        .flat_map(|i| (i + 1..vectors.len()).map(move |j| (i, j)))
        .map(|(i, j)| (alike(&vectors[i], &vectors[j]), i, j))
        .filter(|(score, ..)| *score >= RELATED)
        .collect();
    related.sort_by(|a, b| b.0.total_cmp(&a.0));
    related
        .into_iter()
        .take(MOST_PAIRS)
        .filter_map(|(_, i, j)| {
            let (said, found) = conflict(&chunks[i], &chunks[j])?;
            Some(Disagreement {
                first: Statement {
                    document: uris[i].clone(),
                    text: said,
                },
                second: Statement {
                    document: uris[j].clone(),
                    text: found,
                },
            })
        })
        .take(MOST_DISAGREEMENTS)
        .collect()
}

fn conflict(first: &[Chunk], second: &[Chunk]) -> Option<(String, String)> {
    let known: HashMap<String, Chunk> = second
        .iter()
        .take(MOST_CHUNKS)
        .map(|chunk| (chunk.id.clone(), chunk.clone()))
        .collect();
    let source = Source {
        tag: "S1".into(),
        document_id: second.first()?.document_id.clone(),
        revision: second.first()?.revision,
        chunk_ids: second
            .iter()
            .take(MOST_CHUNKS)
            .map(|chunk| chunk.id.clone())
            .collect(),
        start: 0,
        end: 0,
        text: String::new(),
        tokens: 0,
        score: 0.0,
    };
    let sources = [source];
    first.iter().take(MOST_CHUNKS).find_map(|chunk| {
        answer_sentences(&chunk.text)
            .into_iter()
            .find_map(|(start, end)| {
                let said = chunk.text[start..end].trim();
                let check =
                    contradiction_cited(0, said, (start, end), &sources, &known, Vec::new())?;
                Some((said.to_string(), check.evidence.into_iter().next()?.text))
            })
    })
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
            if !taken[j] && alike(&vectors[i], &vectors[j]) >= NEAR_COPY {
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
            chunks: vec![Chunk {
                id: uri.into(),
                index_id: "index".into(),
                document_id: uri.into(),
                revision: 1,
                ordinal: 0,
                start: 0,
                end: words.len(),
                heading_path: Vec::new(),
                text: words.into(),
                tokens: 0,
            }],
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

    #[test]
    fn two_files_that_state_different_numbers_are_named_with_both_sentences() {
        let order = order(vec![
            document("old.md", [1.0, 0.0, 0.0], "The ferry ticket costs 4 euros."),
            document(
                "new.md",
                [0.9, 0.44, 0.0],
                "The ferry ticket costs 6 euros.",
            ),
            document("far.md", [0.0, 0.0, 1.0], "The ferry ticket costs 9 euros."),
        ]);

        let [found] = order.disagreements.as_slice() else {
            panic!("{:?}", order.disagreements);
        };
        assert_eq!(found.first.document, "old.md");
        assert_eq!(found.second.document, "new.md");
        assert!(found.first.text.contains('4'));
        assert!(found.second.text.contains('6'));
    }
}
