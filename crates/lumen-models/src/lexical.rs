use lumen_core::Result;
use lumen_core::text::lexical_overlap;
use lumen_core::traits::{Reranker, Verifier};

pub struct LexicalReranker;

impl Reranker for LexicalReranker {
    fn id(&self) -> &str {
        "lexical"
    }

    fn score(&self, query: &str, passages: &[String]) -> Result<Vec<f32>> {
        Ok(passages.iter().map(|p| lexical_overlap(query, p)).collect())
    }
}

pub struct LexicalVerifier;

impl Verifier for LexicalVerifier {
    fn id(&self) -> &str {
        "lexical"
    }

    fn entailment(&self, claim: &str, premises: &[String]) -> Result<Vec<f32>> {
        Ok(premises.iter().map(|p| lexical_overlap(claim, p)).collect())
    }
}
