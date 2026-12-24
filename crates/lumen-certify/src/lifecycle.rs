use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use lumen_stats::{HorizonDesign, HorizonMonitor};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::binding::{Binding, canonical_json, sha256_hex};
use crate::error::CertifyError;
use crate::run::rfc3339;

pub const DRIFT_MULTIPLIER: f64 = 2.0;
pub const DRIFT_GAMMA: f64 = 4.0;
pub const DRIFT_HORIZON: u64 = 400;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub checker: Binding,
    pub checker_settings: Value,
    pub calibration_files: Value,
    pub search: Value,
    pub prompt_sha256: String,
    pub answer_model: Value,
}

impl Setup {
    pub fn sha256(&self) -> String {
        sha256_hex(canonical_json(&serde_json::to_value(self).unwrap_or(Value::Null)).as_bytes())
    }

    pub fn changes(&self, running: &Self) -> Vec<String> {
        let mut found: Vec<String> = match self.checker.clone().absorb(&running.checker) {
            Ok(()) => Vec::new(),
            Err(fields) => fields.iter().map(|f| format!("checker {f}")).collect(),
        };
        let mut differ = |name: &str, same: bool| {
            if !same {
                found.push(name.to_string());
            }
        };
        let same = |a: &Value, b: &Value| canonical_json(a) == canonical_json(b);
        differ(
            "checker settings",
            same(&self.checker_settings, &running.checker_settings),
        );
        differ(
            "calibration",
            same(&self.calibration_files, &running.calibration_files),
        );
        differ("search settings", same(&self.search, &running.search));
        differ("prompt", self.prompt_sha256 == running.prompt_sha256);
        differ(
            "answer model",
            same(&self.answer_model, &running.answer_model),
        );
        found
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Snapshot(pub BTreeMap<String, String>);

impl Snapshot {
    pub fn sha256(&self) -> String {
        sha256_hex(canonical_json(&serde_json::to_value(self).unwrap_or(Value::Null)).as_bytes())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn changed(&self, now: &Self) -> BTreeSet<String> {
        self.0
            .iter()
            .filter(|(key, hash)| now.0.get(*key) != Some(hash))
            .map(|(key, _)| key)
            .chain(now.0.keys().filter(|key| !self.0.contains_key(*key)))
            .cloned()
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CertificateState {
    Valid,
    Aged,
    Withdrawn,
}

impl fmt::Display for CertificateState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Valid => "valid",
            Self::Aged => "aged",
            Self::Withdrawn => "withdrawn",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Withdrawal {
    pub at: String,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriftBatch {
    pub added_at: String,
    pub claims: Vec<String>,
    pub outcomes: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lifecycle {
    pub state: CertificateState,
    pub issued_bound: f64,
    pub bound: f64,
    pub target: f64,
    pub changed_share: f64,
    pub changed: BTreeSet<String>,
    pub smallest_corpus: usize,
    pub drift: Vec<DriftBatch>,
    pub withdrawn: Option<Withdrawal>,
    pub reviewed_at: String,
}

impl Lifecycle {
    pub fn new(issued_bound: f64, target: f64, corpus: usize, issued_at: &str) -> Self {
        Self {
            state: CertificateState::Valid,
            issued_bound,
            bound: issued_bound,
            target,
            changed_share: 0.0,
            changed: BTreeSet::new(),
            smallest_corpus: corpus,
            drift: Vec::new(),
            withdrawn: None,
            reviewed_at: issued_at.to_string(),
        }
    }

    pub fn withdraw(&mut self, reasons: Vec<String>, at: &str) {
        if self.withdrawn.is_none() {
            self.state = CertificateState::Withdrawn;
            self.withdrawn = Some(Withdrawal {
                at: at.to_string(),
                reasons,
            });
        }
    }

    pub fn review(
        &mut self,
        issued: (&Setup, &Snapshot),
        running: (&Setup, &Snapshot),
        now_ms: i64,
    ) -> CertificateState {
        if self.withdrawn.is_some() {
            return self.state;
        }
        let at = rfc3339(now_ms);
        self.reviewed_at.clone_from(&at);
        self.changed.extend(issued.1.changed(running.1));
        self.smallest_corpus = self.smallest_corpus.min(running.1.len());
        self.changed_share = share(self.changed.len(), self.smallest_corpus);
        self.bound = self.issued_bound + self.changed_share;
        if !self.changed.is_empty() {
            self.state = CertificateState::Aged;
        }
        let mut reasons: Vec<String> = issued
            .0
            .changes(running.0)
            .into_iter()
            .map(|change| format!("{change} changed"))
            .collect();
        let within = self.bound <= self.target;
        if !within {
            reasons.push(format!(
                "bound {:.4} passed the target {:.4} with {:.2}% of the corpus changed",
                self.bound,
                self.target,
                100.0 * self.changed_share
            ));
        }
        if !reasons.is_empty() {
            self.withdraw(reasons, &at);
        }
        self.state
    }

    pub fn observe(
        &mut self,
        claims: Vec<String>,
        outcomes: &[bool],
        now_ms: i64,
    ) -> Result<CertificateState, CertifyError> {
        self.check_usable()?;
        let design = HorizonDesign::new(self.target, DRIFT_MULTIPLIER, DRIFT_GAMMA, DRIFT_HORIZON)?;
        let at = rfc3339(now_ms);
        self.drift.push(DriftBatch {
            added_at: at.clone(),
            claims,
            outcomes: outcomes
                .iter()
                .map(|&flagged| if flagged { '1' } else { '0' })
                .collect(),
        });
        let mut monitor = HorizonMonitor::new(&design);
        for outcome in self.drift.iter().flat_map(|b| b.outcomes.chars()) {
            monitor.observe(outcome != '0');
        }
        if let Some(label) = monitor.alarm() {
            self.withdraw(vec![format!("drift alarm at label {label}")], &at);
        }
        Ok(self.state)
    }

    pub fn check_usable(&self) -> Result<(), CertifyError> {
        match &self.withdrawn {
            None => Ok(()),
            Some(withdrawal) => Err(CertifyError::Withdrawn {
                at: withdrawal.at.clone(),
                reasons: withdrawal.reasons.join("; "),
            }),
        }
    }

    pub fn labels(&self) -> usize {
        self.drift.iter().map(|b| b.outcomes.len()).sum()
    }
}

fn share(changed: usize, corpus: usize) -> f64 {
    if changed == 0 {
        0.0
    } else if changed >= corpus {
        1.0
    } else {
        changed as f64 / corpus as f64
    }
}
