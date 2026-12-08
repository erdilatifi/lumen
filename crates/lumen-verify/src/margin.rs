pub const LEXICAL: f32 = 0.30;
pub const NLI: f32 = 0.05;
pub const NLI_SMALL: f32 = 0.25;

use lumen_core::traits::Tuning;

pub fn for_backend(backend: &str, tuning: Option<Tuning>) -> f32 {
    match tuning {
        Some(t) => t.margin,
        None if backend == "lexical" => LEXICAL,
        None if backend == "nli-deberta-v3-small" => NLI_SMALL,
        None => NLI,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitted_margins_follow_the_backend() {
        assert_eq!(for_backend("lexical", None), LEXICAL);
        assert_eq!(for_backend("nli-deberta-v3-xsmall", None), NLI);
        assert_eq!(for_backend("nli-deberta-v3-small-fp32", None), NLI);
    }

    #[test]
    fn a_backend_record_sets_the_margin() {
        let tuning = Tuning {
            supported: 0.7,
            partial: 0.3,
            margin: 0.05,
        };
        assert_eq!(for_backend("minicheck-roberta-large", Some(tuning)), 0.05);
    }
}
