pub const LEXICAL: f32 = 0.30;
pub const NLI: f32 = 0.45;

pub fn for_backend(backend: &str) -> f32 {
    if backend == "lexical" { LEXICAL } else { NLI }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitted_margins_follow_the_backend() {
        assert_eq!(for_backend("lexical"), LEXICAL);
        assert_eq!(for_backend("nli-deberta-v3-xsmall"), NLI);
        assert_eq!(for_backend("nli-deberta-v3-small-fp32"), NLI);
    }
}
