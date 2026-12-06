use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use lumen_stats::Plan;
use lumen_verify::{Report, Request};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::binding::{Binding, sha256_hex};
use crate::error::CertifyError;
use crate::sample::Planted;

pub const RUN_FORMAT: &str = "lumen-certify-run/1";
pub const KEY_FORMAT: &str = "lumen-certify-key/1";
pub const LABELS_FORMAT: &str = "lumen-certify-labels/1";
pub const RECORD_FORMAT: &str = "lumen-record/1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub name: String,
    pub alpha: f64,
    pub delta: f64,
}

impl Preset {
    pub fn named(name: &str) -> Option<Self> {
        let plan = match name {
            "certified" => Plan::certified(),
            "high" => Plan::high(),
            _ => return None,
        };
        Some(Self {
            name: name.to_string(),
            alpha: plan.alpha,
            delta: plan.delta,
        })
    }

    pub fn plan(&self) -> Result<Plan, CertifyError> {
        Ok(Plan::new(self.alpha, self.delta)?)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Source {
    Collection { name: String },
    Log { path: String, sha256: String },
    Natural { path: String, sha256: String },
    Memory,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub format: String,
    pub preset: Preset,
    pub seed: u64,
    pub control_share: f64,
    pub source: Source,
    pub natural: Option<Source>,
    pub assurance: Option<String>,
    pub answers: usize,
    pub donors: usize,
    pub naturals: usize,
    pub targets: [usize; 2],
    pub planted: Vec<Planted>,
    #[serde(default)]
    pub binding: Option<Binding>,
    #[serde(default)]
    pub binding_sha256: Option<String>,
    #[serde(default)]
    pub controls: Option<[usize; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub question: String,
    pub passages: Vec<String>,
    pub sentences: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Synthetic,
    Natural,
}

impl Tier {
    pub const ALL: [Tier; 2] = [Tier::Synthetic, Tier::Natural];

    pub fn index(self) -> usize {
        match self {
            Tier::Synthetic => 0,
            Tier::Natural => 1,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tier::Synthetic => "synthetic",
            Tier::Natural => "natural",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum KeyEntry {
    Answer {
        id: String,
        request: String,
        supports: Vec<Option<f64>>,
    },
    Control {
        id: String,
        request: String,
        tier: Tier,
        planted: usize,
    },
}

impl KeyEntry {
    pub fn id(&self) -> &str {
        match self {
            KeyEntry::Answer { id, .. } | KeyEntry::Control { id, .. } => id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub format: String,
    pub entries: Vec<KeyEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Label {
    pub flagged: Vec<usize>,
    pub seconds: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Labels {
    pub format: String,
    pub reviewer: String,
    pub items: BTreeMap<String, Label>,
}

impl Labels {
    pub fn new(reviewer: &str) -> Self {
        Self {
            format: LABELS_FORMAT.to_string(),
            reviewer: reviewer.to_string(),
            items: BTreeMap::new(),
        }
    }

    pub fn validate(&self, items: &[Item]) -> Result<(), CertifyError> {
        check_reviewer(&self.reviewer)?;
        if self.format != LABELS_FORMAT {
            return Err(CertifyError::Format {
                expected: LABELS_FORMAT,
                found: self.format.clone(),
            });
        }
        for (id, label) in &self.items {
            let item = items
                .iter()
                .find(|i| &i.id == id)
                .ok_or_else(|| CertifyError::UnknownItem(id.clone()))?;
            if let Some(&index) = label.flagged.iter().find(|&&i| i >= item.sentences.len()) {
                return Err(CertifyError::SentenceOutOfRange {
                    item: id.clone(),
                    index,
                    sentences: item.sentences.len(),
                });
            }
        }
        Ok(())
    }

    pub fn flagged(&self, id: &str, sentence: usize) -> bool {
        self.items
            .get(id)
            .is_some_and(|l| l.flagged.contains(&sentence))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordLine {
    pub format: String,
    pub id: String,
    pub at: String,
    pub request: Request,
    pub report: Report,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NaturalLine {
    pub question: String,
    pub passages: Vec<String>,
    pub sentences: Vec<String>,
    pub unsupported: Vec<usize>,
}

pub fn reviewer_order(mut items: Vec<Item>, reviewer: &str) -> Vec<Item> {
    items.sort_by_cached_key(|item| {
        sha256_hex(
            format!(
                "{reviewer}
{}",
                item.id
            )
            .as_bytes(),
        )
    });
    items
}

pub fn rfc3339(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

pub fn check_reviewer(name: &str) -> Result<(), CertifyError> {
    let valid = (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if valid {
        Ok(())
    } else {
        Err(CertifyError::ReviewerName(name.to_string()))
    }
}

#[derive(Debug, Clone)]
pub struct RunDir {
    root: PathBuf,
}

impl RunDir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn labels_path(&self, reviewer: &str) -> PathBuf {
        self.root.join("labels").join(format!("{reviewer}.json"))
    }

    pub fn run(&self) -> Result<Run, CertifyError> {
        read_json(&self.path("run.json"))
    }

    pub fn requests(&self) -> Result<Vec<Request>, CertifyError> {
        read_jsonl(&self.path("requests.jsonl"))
    }

    pub fn items(&self) -> Result<Vec<Item>, CertifyError> {
        read_jsonl(&self.path("items.jsonl"))
    }

    pub fn key(&self) -> Result<Key, CertifyError> {
        read_json(&self.path("key.json"))
    }

    pub fn labels(&self, reviewer: &str) -> Result<Labels, CertifyError> {
        check_reviewer(reviewer)?;
        let path = self.labels_path(reviewer);
        if path.exists() {
            read_json(&path)
        } else {
            Ok(Labels::new(reviewer))
        }
    }

    pub fn reviewers(&self) -> Result<Vec<String>, CertifyError> {
        let dir = self.root.join("labels");
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut names = Vec::new();
        for entry in fs::read_dir(&dir).map_err(CertifyError::io(&dir))? {
            let path = entry.map_err(CertifyError::io(&dir))?.path();
            if path.extension().is_some_and(|e| e == "json")
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            {
                names.push(stem.to_string());
            }
        }
        names.sort();
        Ok(names)
    }

    pub fn save_labels(&self, labels: &Labels, items: &[Item]) -> Result<(), CertifyError> {
        labels.validate(items)?;
        write_json(&self.labels_path(&labels.reviewer), labels)
    }

    pub fn run_sha256(&self) -> Result<String, CertifyError> {
        let mut bytes = Vec::new();
        for name in ["items.jsonl", "key.json"] {
            let path = self.path(name);
            bytes.extend(fs::read(&path).map_err(CertifyError::io(&path))?);
        }
        Ok(sha256_hex(&bytes))
    }
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, CertifyError> {
    let text = fs::read_to_string(path).map_err(CertifyError::io(path))?;
    serde_json::from_str(&text).map_err(|e| CertifyError::Parse {
        path: path.to_path_buf(),
        line: e.line(),
        message: e.to_string(),
    })
}

pub fn read_jsonl<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>, CertifyError> {
    let text = fs::read_to_string(path).map_err(CertifyError::io(path))?;
    parse_jsonl(path, &text)
}

pub fn parse_jsonl<T: DeserializeOwned>(path: &Path, text: &str) -> Result<Vec<T>, CertifyError> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(i, line)| {
            serde_json::from_str(line).map_err(|e| CertifyError::Parse {
                path: path.to_path_buf(),
                line: i + 1,
                message: e.to_string(),
            })
        })
        .collect()
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), CertifyError> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    write_atomic(path, text.as_bytes())
}

pub fn write_jsonl<T: Serialize>(path: &Path, values: &[T]) -> Result<(), CertifyError> {
    let mut text = String::new();
    for value in values {
        text.push_str(&serde_json::to_string(value)?);
        text.push('\n');
    }
    write_atomic(path, text.as_bytes())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), CertifyError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(CertifyError::io(parent))?;
    }
    let partial = path.with_extension("partial");
    fs::write(&partial, bytes).map_err(CertifyError::io(&partial))?;
    fs::rename(&partial, path).map_err(CertifyError::io(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> Item {
        Item {
            id: "x".into(),
            question: String::new(),
            passages: vec![],
            sentences: vec!["a".into(), "b".into()],
        }
    }

    fn label(flagged: Vec<usize>) -> Label {
        Label {
            flagged,
            seconds: 3.0,
        }
    }

    #[test]
    fn reviewer_names_are_short_lowercase_slugs() {
        assert!(check_reviewer("ana-2").is_ok());
        let long = "a".repeat(33);
        for bad in ["", "Ana", "a b", "../x", long.as_str()] {
            assert!(check_reviewer(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn labels_reject_unknown_items_and_sentences() {
        let items = vec![item()];
        let mut labels = Labels::new("ana");
        labels.items.insert("x".into(), label(vec![1]));
        assert!(labels.validate(&items).is_ok());
        labels.items.insert("x".into(), label(vec![2]));
        assert!(matches!(
            labels.validate(&items),
            Err(CertifyError::SentenceOutOfRange { index: 2, .. })
        ));
        labels.items.clear();
        labels.items.insert("y".into(), label(vec![]));
        assert!(matches!(
            labels.validate(&items),
            Err(CertifyError::UnknownItem(_))
        ));
    }

    #[test]
    fn a_parse_error_names_its_line() {
        let err = parse_jsonl::<Item>(Path::new("f.jsonl"), "\n{oops}\n").unwrap_err();
        assert!(matches!(err, CertifyError::Parse { line: 2, .. }));
    }

    #[test]
    fn labels_round_trip_through_an_atomic_write() {
        let dir = tempfile::tempdir().unwrap();
        let run = RunDir::new(dir.path());
        let mut labels = Labels::new("ana");
        labels.items.insert("x".into(), label(vec![0]));
        run.save_labels(&labels, &[item()]).unwrap();
        assert_eq!(run.labels("ana").unwrap(), labels);
        assert_eq!(run.reviewers().unwrap(), vec!["ana".to_string()]);
        assert!(run.labels("bob").unwrap().items.is_empty());
    }

    #[test]
    fn timestamps_are_utc_rfc3339() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_764_414_245_000), "2025-11-29T11:04:05Z");
        assert_eq!(rfc3339(951_782_400_000), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn each_reviewer_gets_a_stable_order_of_the_same_items() {
        let items: Vec<Item> = (0..40)
            .map(|i| Item {
                id: format!("i{i:03}"),
                ..item()
            })
            .collect();
        let ids = |order: Vec<Item>| order.into_iter().map(|i| i.id).collect::<Vec<_>>();
        let a = ids(reviewer_order(items.clone(), "ana"));
        let b = ids(reviewer_order(items.clone(), "ben"));
        assert_eq!(a, ids(reviewer_order(items.clone(), "ana")));
        assert_ne!(a, b);
        let mut sorted = b;
        sorted.sort();
        assert_eq!(sorted, ids(items));
    }
}
