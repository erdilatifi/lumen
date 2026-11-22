use crate::Result;
use crate::text::lexical_overlap;
use crate::traits::Verifier;

pub struct LexicalVerifier;

impl Verifier for LexicalVerifier {
    fn id(&self) -> &str {
        "lexical"
    }

    fn entailment(&self, claim: &str, premises: &[String]) -> Result<Vec<f32>> {
        Ok(premises.iter().map(|p| lexical_overlap(claim, p)).collect())
    }
}
