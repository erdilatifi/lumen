use std::path::{Path, PathBuf};
use std::sync::Arc;

use lumen_core::config::PipelineConfig;
use lumen_core::{Error, Result};
use lumen_llm::ProviderConfig;
use lumen_store::Sampling;
use lumen_verify::Limits;
use lumen_verify::typed::Glossary;
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub data_dir: PathBuf,
    pub configs_dir: PathBuf,
    pub models_dir: PathBuf,
    pub web_dir: Option<PathBuf>,
    pub pipeline: PipelineConfig,
    pub providers: Vec<ProviderConfig>,
    pub vector_backend: String,
    pub qdrant_url: Option<String>,
    pub require_auth: bool,
    pub rate_per_minute: u32,
    pub latency_budget_ms: u64,
    pub no_llm: bool,
    pub verify_open: bool,
    pub verify_limits: Limits,
    pub glossary: Arc<Glossary>,
    pub sampling: Sampling,
    pub capture_verify: bool,
    pub retention_days: u32,
    pub review: ReviewConfig,
    pub consolidation: ConsolidationConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsolidationConfig {
    pub nightly: bool,
    pub catch_up: bool,
    pub hour_utc: u32,
    pub idle_seconds: u64,
    pub min_free_mb: u64,
    pub serve_memory: bool,
    pub explore: bool,
    pub project_ranking: bool,
    pub local_training: bool,
    pub display_probability: bool,
    pub check_again: bool,
}

impl Default for ConsolidationConfig {
    fn default() -> Self {
        Self {
            nightly: true,
            catch_up: false,
            hour_utc: 2,
            idle_seconds: 300,
            min_free_mb: 1024,
            serve_memory: true,
            explore: false,
            project_ranking: false,
            local_training: false,
            display_probability: false,
            check_again: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReviewConfig {
    pub daily_budget: u32,
    pub control_share: f64,
}

pub const DEFAULT_REVIEW_BUDGET: u32 = 10;
pub const DEFAULT_CONTROL_SHARE: f64 = 0.15;
pub const MAX_REVIEW_BUDGET: u32 = 1000;

impl Default for ReviewConfig {
    fn default() -> Self {
        Self {
            daily_budget: DEFAULT_REVIEW_BUDGET,
            control_share: DEFAULT_CONTROL_SHARE,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProvidersFile {
    providers: Vec<ProviderConfig>,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub fn find_configs_dir() -> PathBuf {
    if let Some(dir) = env("LUMEN_CONFIGS_DIR") {
        return PathBuf::from(dir);
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let exe = std::env::current_exe().ok();
    configs_dir_from(&cwd, exe.as_deref().and_then(Path::parent))
}

fn providers_in(configs_dir: &Path) -> Result<Vec<ProviderConfig>> {
    let path = configs_dir.join("providers.yaml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(Vec::new());
    };
    serde_yaml_ng::from_str::<ProvidersFile>(&text)
        .map(|file| file.providers)
        .map_err(|e| Error::Config(format!("{}: {e}", path.display())))
}

fn has_configs(dir: &Path) -> bool {
    dir.join("configs").join("pipelines").is_dir()
}

pub fn configs_dir_from(cwd: &Path, exe_dir: Option<&Path>) -> PathBuf {
    cwd.ancestors()
        .chain(exe_dir)
        .find(|dir| has_configs(dir))
        .map_or_else(|| PathBuf::from("configs"), |dir| dir.join("configs"))
}

fn verify_limits() -> Limits {
    let default = Limits::default();
    let read =
        |name: &str, fallback: usize| env(name).and_then(|v| v.parse().ok()).unwrap_or(fallback);
    Limits {
        max_passages: read("LUMEN_VERIFY_MAX_PASSAGES", default.max_passages),
        max_sentences: read("LUMEN_VERIFY_MAX_SENTENCES", default.max_sentences),
        max_bytes: read("LUMEN_VERIFY_MAX_BYTES", default.max_bytes),
    }
}

fn review() -> ReviewConfig {
    let default = ReviewConfig::default();
    ReviewConfig {
        daily_budget: env("LUMEN_REVIEW_DAILY_BUDGET")
            .and_then(|v| v.parse().ok())
            .map_or(default.daily_budget, |v: u32| v.min(MAX_REVIEW_BUDGET)),
        control_share: env("LUMEN_REVIEW_CONTROL_SHARE")
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && (0.0..=0.5).contains(v))
            .unwrap_or(default.control_share),
    }
}

fn on_unless_off(value: Option<String>) -> bool {
    value.is_none_or(|v| v != "0" && v != "false")
}

fn consolidation() -> ConsolidationConfig {
    let default = ConsolidationConfig::default();
    let read =
        |name: &str, fallback: u64| env(name).and_then(|v| v.parse().ok()).unwrap_or(fallback);
    ConsolidationConfig {
        nightly: on_unless_off(env("LUMEN_LEARNING_CONSOLIDATE")),
        catch_up: env("LUMEN_LEARNING_CATCH_UP").is_some_and(|v| v == "1" || v == "true"),
        hour_utc: read("LUMEN_LEARNING_CONSOLIDATE_HOUR", default.hour_utc.into()).min(23) as u32,
        idle_seconds: read("LUMEN_LEARNING_IDLE_SECONDS", default.idle_seconds),
        min_free_mb: read("LUMEN_LEARNING_MIN_FREE_MB", default.min_free_mb),
        serve_memory: on_unless_off(env("LUMEN_LEARNING_MEMORY")),
        explore: env("LUMEN_LEARNING_EXPLORE").is_some_and(|v| v == "1" || v == "true"),
        project_ranking: env("LUMEN_LEARNING_PROJECT_RANKING")
            .is_some_and(|v| v == "1" || v == "true"),
        local_training: env("LUMEN_LEARNING_ADAPTER").is_some_and(|v| v == "1" || v == "true"),
        display_probability: env("LUMEN_LEARNING_DISPLAY").is_some_and(|v| v == "1" || v == "true"),
        check_again: env("LUMEN_LEARNING_CHECK_AGAIN").is_some_and(|v| v == "1" || v == "true"),
    }
}

fn sampling() -> Sampling {
    let default = Sampling::default();
    let read = |name: &str, fallback: f64| {
        env(name)
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(fallback)
    };
    Sampling {
        audit_p: read("LUMEN_AUDIT_P", default.audit_p).min(1.0),
        beta: read("LUMEN_ACTIVE_BETA", default.beta),
        disagreement_weight: read(
            "LUMEN_ACTIVE_WEIGHT_DISAGREEMENT",
            default.disagreement_weight,
        ),
        uncertainty_weight: read(
            "LUMEN_ACTIVE_WEIGHT_UNCERTAINTY",
            default.uncertainty_weight,
        ),
        dispute_weight: read("LUMEN_ACTIVE_WEIGHT_DISPUTE", default.dispute_weight),
        feedback_weight: read("LUMEN_ACTIVE_WEIGHT_FEEDBACK", default.feedback_weight),
    }
}

impl ServerConfig {
    pub fn load(data_dir: Option<&Path>) -> Result<Self> {
        let configs_dir = find_configs_dir();
        let data_dir = data_dir
            .map(Path::to_path_buf)
            .or_else(|| env("LUMEN_DATA_DIR").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from(".lumen"));
        let pipeline = Self::pipeline_named(
            &configs_dir,
            &env("LUMEN_PIPELINE").unwrap_or_else(|| "default".into()),
        )?;
        let providers = providers_in(&configs_dir)?;
        let providers = match env("LUMEN_LLM_PROVIDER") {
            Some(only) => {
                let mut chosen: Vec<ProviderConfig> = providers
                    .iter()
                    .filter(|p| p.name == only)
                    .cloned()
                    .map(|p| ProviderConfig {
                        named_only: false,
                        ..p
                    })
                    .collect();
                chosen.extend(providers.into_iter().filter(|p| p.name != only));
                chosen
            }
            None => providers,
        };
        let web_dir = env("LUMEN_WEB_DIR").map(PathBuf::from).or_else(|| {
            let candidate = configs_dir.parent().map(|p| p.join("web").join("dist"))?;
            candidate.is_dir().then_some(candidate)
        });
        Ok(Self {
            models_dir: env("LUMEN_MODELS_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(lumen_models::models_dir),
            data_dir,
            configs_dir,
            web_dir,
            pipeline,
            providers,
            vector_backend: env("LUMEN_VECTOR_BACKEND").unwrap_or_else(|| "flat".into()),
            qdrant_url: env("QDRANT_URL"),
            require_auth: env("LUMEN_REQUIRE_AUTH").is_some_and(|v| v == "1" || v == "true"),
            rate_per_minute: env("LUMEN_RATE_PER_MINUTE")
                .and_then(|v| v.parse().ok())
                .unwrap_or(600),
            latency_budget_ms: env("LUMEN_LATENCY_BUDGET_MS")
                .and_then(|v| v.parse().ok())
                .unwrap_or(lumen_models::system().settings.latency_budget_ms),
            no_llm: env("LUMEN_NO_LLM").is_some_and(|v| v == "1" || v == "true"),
            verify_open: env("LUMEN_VERIFY_OPEN").is_some_and(|v| v == "1" || v == "true"),
            verify_limits: verify_limits(),
            glossary: Arc::default(),
            sampling: sampling(),
            capture_verify: env("LUMEN_LEARNING_CAPTURE_VERIFY")
                .is_none_or(|v| v != "0" && v != "false"),
            retention_days: env("LUMEN_LEARNING_RETENTION_DAYS")
                .and_then(|v| v.parse().ok())
                .unwrap_or(lumen_store::DEFAULT_RETENTION_DAYS),
            review: review(),
            consolidation: consolidation(),
        })
    }

    pub fn pipeline_named(configs_dir: &Path, name: &str) -> Result<PipelineConfig> {
        let path = configs_dir.join("pipelines").join(format!("{name}.yaml"));
        if path.exists() {
            PipelineConfig::load(&path)
        } else if name == "default" {
            Ok(PipelineConfig::default())
        } else {
            Err(Error::Config(format!(
                "pipeline '{name}' not found in {}",
                path.display()
            )))
        }
    }

    pub fn prompt(&self, name: &str) -> String {
        std::fs::read_to_string(self.configs_dir.join("prompts").join(format!("{name}.md"))).unwrap_or_else(|_| {
            "Answer only from the sources. Cite every sentence with [S1] style tags. If the sources do not contain the answer, reply: I cannot answer this from the indexed documents.".into()
        })
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("lumen.db")
    }

    pub fn index_dir(&self, index_id: &str) -> PathBuf {
        self.data_dir.join("indexes").join(index_id)
    }

    pub fn calibration_path(&self) -> PathBuf {
        self.data_dir.join("calibration.json")
    }

    pub fn collection_calibrations_path(&self) -> PathBuf {
        self.data_dir.join("calibrations.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_providers_file_names_itself_and_the_key() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("providers.yaml"),
            "providers:\n  - name: a\n    base_url: http://x\n    model: m\n    api_key: k\n",
        )
        .unwrap();
        let error = providers_in(dir.path()).unwrap_err().to_string();
        assert!(error.contains("providers.yaml"), "{error}");
        assert!(error.contains("unknown field `api_key`"), "{error}");
    }

    #[test]
    fn a_zero_or_false_turns_memory_serving_off_and_anything_else_leaves_it_on() {
        assert!(on_unless_off(None));
        assert!(on_unless_off(Some("1".into())));
        assert!(!on_unless_off(Some("0".into())));
        assert!(!on_unless_off(Some("false".into())));
    }
}
