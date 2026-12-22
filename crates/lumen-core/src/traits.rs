use std::sync::Arc;

use crate::Result;
use crate::types::{ChunkDraft, LlmPolicy, SourceDoc};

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    pub supported: f32,
    pub partial: f32,
    pub margin: f32,
}

pub trait Verifier: Send + Sync {
    fn id(&self) -> &str;
    fn entailment(&self, claim: &str, premises: &[String]) -> Result<Vec<f32>>;

    fn tuning(&self) -> Option<Tuning> {
        None
    }

    fn under(&self, _policy: LlmPolicy) -> Result<Option<Arc<dyn Verifier>>> {
        Ok(None)
    }
}

pub fn under(verifier: Arc<dyn Verifier>, policy: LlmPolicy) -> Result<Arc<dyn Verifier>> {
    Ok(verifier.under(policy)?.unwrap_or(verifier))
}

#[derive(Debug, Clone, PartialEq)]
pub struct TagSpan {
    pub start: usize,
    pub end: usize,
    pub label: String,
    pub score: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReadSpan {
    pub start: usize,
    pub end: usize,
    pub margin: f32,
}

pub trait Reader: Send + Sync {
    fn id(&self) -> &str;
    fn read(&self, question: &str, passages: &[String]) -> Result<Vec<Option<ReadSpan>>>;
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
