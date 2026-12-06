use lumen_core::Result;
use lumen_core::text::lexical_overlap;
use lumen_core::traits::Reranker;

pub use lumen_core::lexical::LexicalVerifier;

pub struct LexicalReranker;

impl Reranker for LexicalReranker {
    fn id(&self) -> &str {
        "lexical"
    }

    fn score(&self, query: &str, passages: &[String]) -> Result<Vec<f32>> {
        Ok(passages.iter().map(|p| lexical_overlap(query, p)).collect())
    }
}
