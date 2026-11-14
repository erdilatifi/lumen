use crate::Result;
use crate::types::{ChunkDraft, SourceDoc};

pub trait Chunker: Send + Sync {
    fn signature(&self) -> String;
    fn chunk(&self, doc: &SourceDoc) -> Vec<ChunkDraft>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbedKind {
    Query,
    Passage,
}

pub trait Embedder: Send + Sync {
    fn id(&self) -> &str;
    fn dim(&self) -> usize;
    fn embed(&self, texts: &[String], kind: EmbedKind) -> Result<Vec<Vec<f32>>>;
}

pub trait Reranker: Send + Sync {
    fn id(&self) -> &str;
    fn score(&self, query: &str, passages: &[String]) -> Result<Vec<f32>>;
}

pub trait Verifier: Send + Sync {
    fn id(&self) -> &str;
    fn entailment(&self, claim: &str, premises: &[String]) -> Result<Vec<f32>>;
}

pub fn normalize(v: &mut [f32]) {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        v.iter_mut().for_each(|x| *x /= norm);
    }
}

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
