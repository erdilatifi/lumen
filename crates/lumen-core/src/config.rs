use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PipelineConfig {
    pub name: String,
    pub chunker: ChunkerConfig,
    pub embedder: String,
    pub retrieval: RetrievalConfig,
    pub rerank: RerankConfig,
    pub pack: PackConfig,
    pub generation: GenerationConfig,
    pub verify: VerifyConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChunkerKind {
    Fixed,
    Recursive,
    Semantic,
    Code,
}

impl ChunkerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Recursive => "recursive",
            Self::Semantic => "semantic",
            Self::Code => "code",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ChunkerConfig {
    pub kind: ChunkerKind,
    pub max_tokens: usize,
    pub overlap_tokens: usize,
    pub semantic_threshold: f32,
    pub context: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RetrievalConfig {
    pub dense_k: usize,
    pub keyword_k: usize,
    pub fused_k: usize,
    pub rrf_k: f32,
    pub dense: bool,
    pub keyword: bool,
    pub decompose: bool,
    pub symbols: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RerankConfig {
    pub enabled: bool,
    pub model: String,
    pub top_n: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PackConfig {
    pub budget_tokens: usize,
    pub objective: PackObjective,
    pub lambda: f32,
    pub cap: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PackObjective {
    #[default]
    Rank,
    Mmr,
    Submodular,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct GenerationConfig {
    pub provider: String,
    pub model: Option<String>,
    pub max_tokens: u32,
    pub temperature: f32,
    pub prompt: String,
    pub scrub_instructions: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct VerifyConfig {
    pub enabled: bool,
    pub model: String,
    pub strict: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relevance_min: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relevance_model: Option<String>,
    pub slots: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reader: Option<String>,
    pub complete: bool,
    pub staged: bool,
    pub partial: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cascade: Option<CascadeConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repair: Option<RepairConfig>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RepairConfig {
    pub quote: bool,
    pub rewrite: bool,
    pub max_rewrites: u32,
    pub max_sentences: usize,
    pub budget_ms: u64,
}

impl Default for RepairConfig {
    fn default() -> Self {
        Self {
            quote: true,
            rewrite: true,
            max_rewrites: 1,
            max_sentences: 8,
            budget_ms: 8000,
        }
    }
}

impl RepairConfig {
    fn validate(&self) -> Result<()> {
        if self.max_rewrites > 2 {
            return Err(Error::Config(
                "verify.repair.max_rewrites must be at most 2".into(),
            ));
        }
        if !(1..=20).contains(&self.max_sentences) {
            return Err(Error::Config(
                "verify.repair.max_sentences must be within 1..=20".into(),
            ));
        }
        if !(500..=60_000).contains(&self.budget_ms) {
            return Err(Error::Config(
                "verify.repair.budget_ms must be within 500..=60000".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct CascadeConfig {
    pub model: String,
    pub low: f32,
    pub high: f32,
}

impl Default for CascadeConfig {
    fn default() -> Self {
        Self {
            model: "nli-deberta-v3-small".into(),
            low: 0.3,
            high: 0.9,
        }
    }
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            name: "default".into(),
            chunker: ChunkerConfig::default(),
            embedder: "granite-embedding-small-english-r2".into(),
            retrieval: RetrievalConfig::default(),
            rerank: RerankConfig::default(),
            pack: PackConfig::default(),
            generation: GenerationConfig::default(),
            verify: VerifyConfig::default(),
        }
    }
}

impl Default for ChunkerConfig {
    fn default() -> Self {
        Self {
            kind: ChunkerKind::Recursive,
            max_tokens: 256,
            overlap_tokens: 32,
            semantic_threshold: 0.55,
            context: false,
        }
    }
}

impl Default for RetrievalConfig {
    fn default() -> Self {
        Self {
            dense_k: 40,
            keyword_k: 40,
            fused_k: 20,
            rrf_k: 10.0,
            dense: true,
            keyword: true,
            decompose: true,
            symbols: false,
        }
    }
}

impl Default for RerankConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            model: "granite-reranker-english-r2".into(),
            top_n: 10,
        }
    }
}

impl Default for PackConfig {
    fn default() -> Self {
        Self {
            budget_tokens: 2000,
            objective: PackObjective::Rank,
            lambda: 0.7,
            cap: 2,
        }
    }
}

impl Default for GenerationConfig {
    fn default() -> Self {
        Self {
            provider: "default".into(),
            model: None,
            max_tokens: 512,
            temperature: 0.1,
            prompt: "answer".into(),
            scrub_instructions: false,
        }
    }
}

impl Default for VerifyConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            model: "lexical".into(),
            strict: true,
            relevance_min: None,
            relevance_model: None,
            slots: false,
            reader: None,
            complete: false,
            staged: false,
            partial: false,
            cascade: None,
            repair: None,
        }
    }
}

impl PipelineConfig {
    pub fn relevance_model(&self) -> &str {
        self.verify
            .relevance_model
            .as_deref()
            .unwrap_or(&self.rerank.model)
    }

    pub fn from_yaml(text: &str) -> Result<Self> {
        let config: Self =
            serde_yaml_ng::from_str(text).map_err(|e| Error::Config(e.to_string()))?;
        config.validate()?;
        Ok(config)
    }

    pub fn load(path: &std::path::Path) -> Result<Self> {
        Self::from_yaml(&std::fs::read_to_string(path)?).map_err(|e| match e {
            Error::Config(reason) => Error::Config(format!("{}: {reason}", path.display())),
            other => other,
        })
    }

    pub fn validate(&self) -> Result<()> {
        let c = &self.chunker;
        if c.max_tokens < 16 {
            return Err(Error::Config(
                "chunker.max_tokens must be at least 16".into(),
            ));
        }
        if c.overlap_tokens >= c.max_tokens {
            return Err(Error::Config(
                "chunker.overlap_tokens must be below max_tokens".into(),
            ));
        }
        if !self.retrieval.dense && !self.retrieval.keyword {
            return Err(Error::Config(
                "retrieval needs dense, keyword or both".into(),
            ));
        }
        if self.pack.budget_tokens == 0 {
            return Err(Error::Config("pack.budget_tokens must be positive".into()));
        }
        if !(0.0..=1.0).contains(&self.pack.lambda) || self.pack.cap == 0 {
            return Err(Error::Config(
                "pack.lambda must be within 0..=1 and pack.cap positive".into(),
            ));
        }
        if let Some(cascade) = &self.verify.cascade {
            cascade.validate(&self.verify.model)?;
        }
        if let Some(repair) = &self.verify.repair {
            repair.validate()?;
        }
        Ok(())
    }

    pub fn chunker_signature(&self) -> String {
        let c = &self.chunker;
        match c.kind {
            crate::config::ChunkerKind::Semantic => {
                format!(
                    "semantic-{}-{}-{}",
                    c.max_tokens, c.semantic_threshold, self.embedder
                )
            }
            kind => format!("{}-{}-{}", kind.as_str(), c.max_tokens, c.overlap_tokens),
        }
    }
}

impl CascadeConfig {
    pub fn validate(&self, small: &str) -> Result<()> {
        if !(0.0 <= self.low && self.low < self.high && self.high <= 1.01) {
            return Err(Error::Config(
                "verify.cascade needs 0 <= low < high <= 1.01".into(),
            ));
        }
        if self.model == small {
            return Err(Error::Config(
                "verify.cascade.model must differ from verify.model".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_misspelled_key_is_named_instead_of_ignored() {
        for (yaml, key) in [
            ("rerank:\n  enable: true\n", "enable"),
            ("retreival:\n  dense_k: 5\n", "retreival"),
            ("verify:\n  cascade:\n    lo: 0.2\n", "lo"),
        ] {
            let error = PipelineConfig::from_yaml(yaml).unwrap_err().to_string();
            assert!(error.contains(&format!("unknown field `{key}`")), "{error}");
        }
    }

    #[test]
    fn partial_yaml_fills_defaults() {
        let c =
            PipelineConfig::from_yaml("name: small\nchunker:\n  kind: fixed\n  max_tokens: 128\n")
                .unwrap();
        assert_eq!(c.chunker.kind, ChunkerKind::Fixed);
        assert_eq!(c.chunker.overlap_tokens, 32);
        assert_eq!(c.pack.budget_tokens, 2000);
        assert_eq!(c.chunker_signature(), "fixed-128-32");
    }

    #[test]
    fn the_relevance_model_falls_back_to_the_rerank_model() {
        let c = PipelineConfig::from_yaml("rerank:\n  model: a\n").unwrap();
        assert_eq!(c.relevance_model(), "a");
        let c = PipelineConfig::from_yaml("rerank:\n  model: a\nverify:\n  relevance_model: b\n")
            .unwrap();
        assert_eq!((c.rerank.model.as_str(), c.relevance_model()), ("a", "b"));
    }

    #[test]
    fn every_shipped_pipeline_parses() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs/pipelines");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            PipelineConfig::from_yaml(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
    }

    #[test]
    fn the_default_and_commercial_pipelines_load_only_commercially_cleared_models() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs/pipelines");
        let shipped = ["default.yaml", "commercial.yaml"]
            .map(|name| PipelineConfig::load(&dir.join(name)).unwrap());
        for c in shipped.iter().chain([&PipelineConfig::default()]) {
            assert_eq!(
                (
                    c.embedder.as_str(),
                    c.rerank.model.as_str(),
                    c.relevance_model()
                ),
                (
                    "granite-embedding-small-english-r2",
                    "granite-reranker-english-r2",
                    "granite-reranker-english-r2",
                ),
                "{}",
                c.name
            );
            assert!(
                ["nli-deberta-v3-xsmall", "lexical"].contains(&c.verify.model.as_str()),
                "{}",
                c.name
            );
        }
    }

    #[test]
    fn rejects_overlap_above_size() {
        let err = PipelineConfig::from_yaml("chunker:\n  max_tokens: 32\n  overlap_tokens: 40\n");
        assert!(err.is_err());
    }

    #[test]
    fn rejects_unknown_chunker() {
        assert!(PipelineConfig::from_yaml("chunker:\n  kind: magic\n").is_err());
    }

    #[test]
    fn repair_is_off_by_default_and_its_limits_are_checked() {
        let default = PipelineConfig::default();
        assert!(default.verify.repair.is_none());
        assert!(
            !serde_yaml_ng::to_string(&default)
                .unwrap()
                .contains("repair")
        );
        let on = PipelineConfig::from_yaml("verify:\n  repair: {}\n").unwrap();
        assert_eq!(on.verify.repair, Some(RepairConfig::default()));
        for bad in [
            "max_rewrites: 3",
            "max_sentences: 0",
            "max_sentences: 21",
            "budget_ms: 499",
            "budget_ms: 60001",
        ] {
            let yaml = format!("verify:\n  repair:\n    {bad}\n");
            assert!(PipelineConfig::from_yaml(&yaml).is_err(), "{bad}");
        }
    }

    #[test]
    fn cascade_defaults_and_validation() {
        let c = PipelineConfig::from_yaml(
            "verify:
  model: nli-deberta-v3-xsmall
  cascade: {}
",
        )
        .unwrap();
        assert_eq!(c.verify.cascade, Some(CascadeConfig::default()));
        assert!(PipelineConfig::default().verify.cascade.is_none());
        let same = "verify:
  model: nli-deberta-v3-small
  cascade: {}
";
        assert!(PipelineConfig::from_yaml(same).is_err());
        let inverted = "verify:
  cascade:
    low: 0.9
    high: 0.3
";
        assert!(PipelineConfig::from_yaml(inverted).is_err());
        let wide = "verify:
  cascade:
    low: 0.0
    high: 1.01
";
        assert!(PipelineConfig::from_yaml(wide).is_ok());
    }
}
