use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lumen_core::traits::Tuning;
use lumen_core::{Error, Result};
use serde::Deserialize;

use crate::registry::sha256_file;

pub const RECORD: &str = "backend.json";
const WEIGHTS: &str = "model.onnx";
pub const MIN_PREMISE_TOKENS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Input {
    Pair,
    Template,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Output {
    Sequence,
    FirstToken,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Thresholds {
    pub supported: f32,
    pub partial: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BackendRecord {
    pub name: String,
    pub input: Input,
    #[serde(default)]
    pub template: Option<String>,
    pub output: Output,
    pub supported_index: usize,
    pub max_tokens: usize,
    pub thresholds: Thresholds,
    pub margin: f32,
    pub licence: String,
    pub source: String,
    pub revision: String,
    pub onnx_sha256: String,
    #[serde(default)]
    pub external_data_sha256: BTreeMap<String, String>,
    #[serde(default)]
    pub base_id: Option<String>,
    #[serde(default)]
    pub min_serving_class: Option<String>,
    #[serde(default)]
    pub resident_mb: Option<u64>,
    #[serde(default)]
    pub adapter: Option<TrainedAdapter>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TrainedAdapter {
    #[serde(default)]
    pub data_sha256: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum WeightsError {
    #[error(
        "backend '{backend}' is not loaded: {file} has sha256 {found}, but backend.json expects {expected}; the file was changed or damaged, so export or copy it again"
    )]
    Mismatch {
        backend: String,
        file: String,
        expected: String,
        found: String,
    },
    #[error(
        "backend '{backend}' is not loaded: cannot read {file}, which backend.json expects with sha256 {expected}: {source}"
    )]
    Unreadable {
        backend: String,
        file: String,
        expected: String,
        source: Error,
    },
}

impl From<WeightsError> for Error {
    fn from(error: WeightsError) -> Self {
        Error::Model(error.to_string())
    }
}

impl BackendRecord {
    pub fn check_weights(
        &self,
        dir: &Path,
        known_onnx_sha256: Option<&str>,
    ) -> std::result::Result<(), WeightsError> {
        if self.onnx_sha256.trim().is_empty() {
            tracing::warn!(backend = %self.name, "backend.json stores no onnx_sha256, so model.onnx is loaded unchecked");
        } else {
            self.check_file(dir, WEIGHTS, &self.onnx_sha256, known_onnx_sha256)?;
        }
        for (file, expected) in &self.external_data_sha256 {
            self.check_file(dir, file, expected, None)?;
        }
        for file in self.unlisted_data(dir) {
            tracing::warn!(backend = %self.name, file, "backend.json stores no hash for this external data file, so it is loaded unchecked");
        }
        Ok(())
    }

    fn check_file(
        &self,
        dir: &Path,
        file: &str,
        expected: &str,
        known: Option<&str>,
    ) -> std::result::Result<(), WeightsError> {
        let found = match known {
            Some(known) => known.to_string(),
            None => sha256_file(&dir.join(file)).map_err(|source| WeightsError::Unreadable {
                backend: self.name.clone(),
                file: file.to_string(),
                expected: expected.to_string(),
                source,
            })?,
        };
        if found.eq_ignore_ascii_case(expected.trim()) {
            return Ok(());
        }
        Err(WeightsError::Mismatch {
            backend: self.name.clone(),
            file: file.to_string(),
            expected: expected.to_string(),
            found,
        })
    }

    fn unlisted_data(&self, dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|file| file.starts_with(WEIGHTS) && file != WEIGHTS)
            .filter(|file| !self.external_data_sha256.contains_key(file))
            .collect()
    }

    pub fn trained_on(&self) -> Result<Option<&str>> {
        match &self.adapter {
            Some(adapter) => adapter
                .data_sha256
                .as_deref()
                .filter(|hash| !hash.is_empty())
                .map(Some)
                .ok_or_else(|| {
                    Error::Invalid(format!(
                        "{}: backend.json does not name the data the adapter was trained on",
                        self.name
                    ))
                }),
            None => Ok(None),
        }
    }

    pub fn parse(text: &str) -> Result<Self> {
        let record: Self =
            serde_json::from_str(text).map_err(|e| Error::Model(format!("{RECORD}: {e}")))?;
        record.validate()?;
        Ok(record)
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(RECORD);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| Error::Model(format!("backend directory {}: {e}", path.display())))?;
        Self::parse(&text)
    }

    fn validate(&self) -> Result<()> {
        let invalid = |why: &str| Err(Error::Model(format!("{RECORD} '{}': {why}", self.name)));
        if self.max_tokens <= MIN_PREMISE_TOKENS {
            return invalid("max_tokens leaves no room for a premise");
        }
        if self.input == Input::Template {
            let template = self.template.as_deref().unwrap_or_default();
            if !template.contains("{premise}") || !template.contains("{claim}") {
                return invalid("a template needs {premise} and {claim}");
            }
        }
        Ok(())
    }

    pub fn tuning(&self) -> Tuning {
        Tuning {
            supported: self.thresholds.supported,
            partial: self.thresholds.partial,
            margin: self.margin,
        }
    }
}

pub fn backend_dir(name: &str, root: &Path) -> Option<PathBuf> {
    match name.strip_prefix("onnx:") {
        Some(dir) => Some(PathBuf::from(dir)),
        None => {
            let dir = root.join("backends").join(name);
            dir.is_dir().then_some(dir)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn record(input: &str, template: Option<&str>, output: &str) -> String {
        serde_json::json!({
            "name": "fixture",
            "input": input,
            "template": template,
            "output": output,
            "supported_index": 1,
            "max_tokens": 64,
            "thresholds": {"supported": 0.5, "partial": 0.2},
            "margin": 0.45,
            "licence": "MIT",
            "source": "https://huggingface.co/example/fixture",
            "revision": "0000000",
            "upstream_sha256": {"model.safetensors": "00"},
            "onnx_sha256": "00",
            "export": {"tool": "lumen-lab backend-export", "quantized": "none"},
            "training_data": {"card_excerpt": "", "card_sha256": "00", "includes_ragtruth": false, "benchmark_tuned": false, "disclosed": true}
        })
        .to_string()
    }

    #[test]
    fn a_record_parses_and_gives_its_tuning() {
        let r = BackendRecord::parse(&record("pair", None, "sequence")).unwrap();
        assert_eq!(
            (r.input, r.output, r.supported_index),
            (Input::Pair, Output::Sequence, 1)
        );
        assert_eq!(
            r.tuning(),
            Tuning {
                supported: 0.5,
                partial: 0.2,
                margin: 0.45
            }
        );
    }

    #[test]
    fn a_template_record_needs_both_slots() {
        let ok = record("template", Some("P: {premise} H: {claim}"), "first_token");
        assert_eq!(
            BackendRecord::parse(&ok).unwrap().output,
            Output::FirstToken
        );
        assert!(
            BackendRecord::parse(&record("template", Some("P: {premise}"), "sequence")).is_err()
        );
        assert!(BackendRecord::parse(&record("template", None, "sequence")).is_err());
        assert!(BackendRecord::parse(&record("pair", None, "logits")).is_err());
    }

    #[test]
    fn backend_dirs_resolve_by_prefix_or_under_the_models_root() {
        let root = std::env::temp_dir().join(format!("lumen-backend-{}", std::process::id()));
        let named = root.join("backends").join("fixture");
        std::fs::create_dir_all(&named).unwrap();
        assert_eq!(backend_dir("fixture", &root), Some(named.clone()));
        assert_eq!(backend_dir("missing", &root), None);
        assert_eq!(backend_dir("onnx:/x/y", &root), Some(PathBuf::from("/x/y")));
        let error = BackendRecord::load(&named).unwrap_err().to_string();
        assert!(error.contains(RECORD), "{error}");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
