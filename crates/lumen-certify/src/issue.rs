use std::path::Path;

use lumen_stats::{
    Answer, ControlBatch, ControlTier, Sentence, StatsError, ThresholdGrid, Verdict, certify,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::binding::{Binding, canonical_json, sha256_hex};
use crate::error::CertifyError;
use crate::run::{
    Item, KeyEntry, Labels, Preset, RunDir, Tier, read_json, write_json, write_jsonl,
};

pub const CERTIFICATE_FORMAT: &str = "lumen-certificate/1";
pub const ASSUMPTION: &str = "reviewer misses on controls are as frequent as misses on real errors";
const REVIEWERS: usize = 2;
const GRID_STEPS: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum CertifiedVerdict {
    Certified { threshold: f64, released_share: f64 },
    NotCertifiable { certifiable_alpha: Option<f64> },
}

impl From<Verdict> for CertifiedVerdict {
    fn from(verdict: Verdict) -> Self {
        match verdict {
            Verdict::Certified {
                step,
                released_share,
            } => Self::Certified {
                threshold: step.threshold,
                released_share,
            },
            Verdict::NotCertifiable { certifiable_alpha } => {
                Self::NotCertifiable { certifiable_alpha }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TierBound {
    pub name: String,
    pub controls: u64,
    pub missed: u64,
    pub upper: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissInfo {
    pub upper: f64,
    pub binding_tier: String,
    pub per_tier: Vec<TierBound>,
    pub assumption: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepInfo {
    pub threshold: f64,
    pub released: u64,
    pub errors: u64,
    pub upper: Option<f64>,
    pub passed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SensitivityRow {
    pub assumed_miss: f64,
    pub verdict: CertifiedVerdict,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    pub items: usize,
    pub answers: usize,
    pub released: u64,
    pub errors: u64,
    pub controls: [u64; 2],
    pub missed: [u64; 2],
    pub disagreements: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CertificateFile {
    pub format: String,
    pub binding: Binding,
    pub binding_sha256: String,
    pub preset: Preset,
    pub verdict: CertifiedVerdict,
    pub released_share: Option<f64>,
    pub target: f64,
    pub miss: MissInfo,
    pub sequence: Vec<StepInfo>,
    pub sensitivity: Vec<SensitivityRow>,
    pub counts: Counts,
    pub reviewers: Vec<String>,
    pub run_sha256: String,
    pub prior_runs: Vec<String>,
    pub issued_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generator: Option<String>,
    #[serde(default)]
    pub certificate_sha256: String,
}

impl CertificateFile {
    pub fn digest(&self) -> String {
        let mut value = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Value::Object(map) = &mut value {
            map.remove("certificate_sha256");
        }
        sha256_hex(canonical_json(&value).as_bytes())
    }

    pub fn load(path: &Path) -> Result<Self, CertifyError> {
        let file: Self = read_json(path)?;
        if file.format != CERTIFICATE_FORMAT {
            return Err(CertifyError::Format {
                expected: CERTIFICATE_FORMAT,
                found: file.format,
            });
        }
        if file.digest() != file.certificate_sha256 {
            return Err(CertifyError::Certificate(format!(
                "{} does not match its certificate_sha256",
                path.display()
            )));
        }
        if file.binding.sha256() != file.binding_sha256 {
            return Err(CertifyError::Certificate(format!(
                "{} does not match its binding_sha256",
                path.display()
            )));
        }
        Ok(file)
    }

    pub fn threshold(&self) -> Option<f64> {
        match self.verdict {
            CertifiedVerdict::Certified { threshold, .. } => Some(threshold),
            CertifiedVerdict::NotCertifiable { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disagreement {
    pub item: String,
    pub sentence: usize,
    pub flagged_by: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Progress {
    pub reviewer: String,
    pub done: usize,
    pub total: usize,
    pub seconds: f64,
}

#[derive(Debug, Clone)]
pub struct Issued {
    pub certificate: CertificateFile,
    pub disagreements: Vec<Disagreement>,
}

pub fn progress(dir: &RunDir) -> Result<Vec<Progress>, CertifyError> {
    let items = dir.items()?;
    dir.reviewers()?
        .into_iter()
        .map(|reviewer| {
            let labels = dir.labels(&reviewer)?;
            Ok(Progress {
                done: items
                    .iter()
                    .filter(|i| labels.items.contains_key(&i.id))
                    .count(),
                total: items.len(),
                seconds: labels.items.values().map(|l| l.seconds).sum(),
                reviewer,
            })
        })
        .collect()
}

pub fn grid() -> ThresholdGrid {
    let points = (0..GRID_STEPS)
        .map(|i| f64::from(100 - 5 * i) / 100.0)
        .collect();
    ThresholdGrid::new(points).unwrap_or_else(|_| unreachable!())
}

pub fn issue(
    dir: &RunDir,
    priors: &[RunDir],
    issued_at: &str,
    generator: Option<&str>,
) -> Result<Issued, CertifyError> {
    let run = dir.run()?;
    let binding = run.binding.clone().ok_or(CertifyError::NotBuilt)?;
    let labelled = Labelled::read(dir)?;
    let (answers, disagreements) = labelled.answers();
    let mut batches = [
        labelled.batch(Tier::Synthetic),
        labelled.batch(Tier::Natural),
    ];
    let mut prior_runs = Vec::with_capacity(priors.len());
    for prior in priors {
        let earlier = Labelled::read(prior)?;
        let prior_binding = prior.run()?.binding_sha256.unwrap_or_default();
        if Some(&prior_binding) != run.binding_sha256.as_ref() {
            return Err(CertifyError::BindingMismatch {
                id: prior.root().display().to_string(),
                fields: "binding_sha256".to_string(),
            });
        }
        for tier in Tier::ALL {
            batches[tier.index()].extend(earlier.batch(tier));
        }
        prior_runs.push(prior.run_sha256()?);
    }
    let tiers = tiers(batches);
    let plan = run.preset.plan()?;
    let certificate = certify(plan, &grid(), &answers, &tiers).map_err(|e| match e {
        StatsError::TooFewControls { tier, have, need } => CertifyError::TooFewControls {
            tier,
            have,
            more: need - have,
        },
        other => CertifyError::Stats(other),
    })?;

    let verdict = CertifiedVerdict::from(certificate.verdict);
    let chosen = certificate.sequence.chosen().copied();
    let per_tier: Vec<TierBound> = tiers
        .iter()
        .zip(certificate.miss.per_tier)
        .map(|(tier, upper)| TierBound {
            name: tier.name.clone(),
            controls: tier.batches.iter().map(|b| b.controls).sum(),
            missed: tier.batches.iter().map(|b| b.missed).sum(),
            upper,
        })
        .collect();
    let counts = Counts {
        items: labelled.items.len(),
        answers: answers.len(),
        released: chosen.map_or(0, |s| s.released),
        errors: chosen.map_or(0, |s| s.errors),
        controls: [per_tier[0].controls, per_tier[1].controls],
        missed: [per_tier[0].missed, per_tier[1].missed],
        disagreements: disagreements.len(),
    };
    let mut file = CertificateFile {
        format: CERTIFICATE_FORMAT.to_string(),
        binding_sha256: binding.sha256(),
        binding,
        preset: run.preset.clone(),
        verdict,
        released_share: match verdict {
            CertifiedVerdict::Certified { released_share, .. } => Some(released_share),
            CertifiedVerdict::NotCertifiable { .. } => None,
        },
        target: certificate.target,
        miss: MissInfo {
            upper: certificate.miss.upper,
            binding_tier: per_tier[certificate.miss.binding_tier].name.clone(),
            per_tier,
            assumption: ASSUMPTION.to_string(),
        },
        sequence: certificate
            .sequence
            .steps
            .iter()
            .map(|s| StepInfo {
                threshold: s.threshold,
                released: s.released,
                errors: s.errors,
                upper: s.upper,
                passed: s.passed,
            })
            .collect(),
        sensitivity: certificate
            .sensitivity
            .iter()
            .map(|s| SensitivityRow {
                assumed_miss: s.assumed_miss,
                verdict: s.verdict.into(),
            })
            .collect(),
        counts,
        reviewers: labelled.reviewers(),
        run_sha256: dir.run_sha256()?,
        prior_runs,
        issued_at: issued_at.to_string(),
        generator: generator.map(str::to_string),
        certificate_sha256: String::new(),
    };
    file.certificate_sha256 = file.digest();
    write_json(&dir.path("certificate.json"), &file)?;
    write_jsonl(&dir.path("disagreements.jsonl"), &disagreements)?;
    Ok(Issued {
        certificate: file,
        disagreements,
    })
}

pub(crate) fn tiers(batches: [Vec<ControlBatch>; 2]) -> [ControlTier; 2] {
    let [synthetic, natural] = batches;
    let natural_controls: u64 = natural.iter().map(|b| b.controls).sum();
    let natural = if natural_controls == 0 {
        ControlTier {
            name: "synthetic".to_string(),
            batches: synthetic.clone(),
        }
    } else {
        ControlTier {
            name: Tier::Natural.name().to_string(),
            batches: natural,
        }
    };
    [
        ControlTier {
            name: Tier::Synthetic.name().to_string(),
            batches: synthetic,
        },
        natural,
    ]
}

pub(crate) struct Labelled {
    items: Vec<Item>,
    entries: Vec<KeyEntry>,
    labels: [Labels; REVIEWERS],
}

impl Labelled {
    pub(crate) fn read(dir: &RunDir) -> Result<Self, CertifyError> {
        let items = dir.items()?;
        let key = dir.key()?;
        let reviewers = dir.reviewers()?;
        if reviewers.len() != REVIEWERS {
            return Err(CertifyError::ReviewerCount(reviewers.len()));
        }
        let mut labels = Vec::with_capacity(REVIEWERS);
        for reviewer in &reviewers {
            let read = dir.labels(reviewer)?;
            read.validate(&items)?;
            let left = items
                .iter()
                .filter(|i| !read.items.contains_key(&i.id))
                .count();
            if left > 0 {
                return Err(CertifyError::Unfinished {
                    reviewer: reviewer.clone(),
                    left,
                });
            }
            labels.push(read);
        }
        let labels: [Labels; REVIEWERS] = labels
            .try_into()
            .map_err(|_| CertifyError::ReviewerCount(reviewers.len()))?;
        Ok(Self {
            items,
            entries: key.entries,
            labels,
        })
    }

    fn reviewers(&self) -> Vec<String> {
        self.labels.iter().map(|l| l.reviewer.clone()).collect()
    }

    fn flagged_by(&self, id: &str, sentence: usize) -> Vec<&str> {
        self.labels
            .iter()
            .filter(|l| l.flagged(id, sentence))
            .map(|l| l.reviewer.as_str())
            .collect()
    }

    pub(crate) fn requests(&self) -> Vec<&str> {
        self.entries
            .iter()
            .filter_map(|e| match e {
                KeyEntry::Answer { request, .. } => Some(request.as_str()),
                KeyEntry::Control { .. } => None,
            })
            .collect()
    }

    pub(crate) fn answers(&self) -> (Vec<Answer>, Vec<Disagreement>) {
        let mut answers = Vec::new();
        let mut disagreements = Vec::new();
        for entry in &self.entries {
            let KeyEntry::Answer { id, supports, .. } = entry else {
                continue;
            };
            let mut sentences = Vec::new();
            for (index, support) in supports.iter().enumerate() {
                let flagged_by = self.flagged_by(id, index);
                if let [one] = flagged_by.as_slice() {
                    disagreements.push(Disagreement {
                        item: id.clone(),
                        sentence: index,
                        flagged_by: one.to_string(),
                    });
                }
                if let Some(support) = support {
                    sentences.push(Sentence {
                        support: *support,
                        flagged: !flagged_by.is_empty(),
                    });
                }
            }
            answers.push(Answer { sentences });
        }
        (answers, disagreements)
    }

    pub(crate) fn batch(&self, tier: Tier) -> Vec<ControlBatch> {
        let (mut controls, mut missed) = (0, 0);
        for entry in &self.entries {
            if let KeyEntry::Control {
                id,
                tier: t,
                planted,
                ..
            } = entry
                && *t == tier
            {
                controls += 1;
                if self.flagged_by(id, *planted).is_empty() {
                    missed += 1;
                }
            }
        }
        if controls == 0 {
            return Vec::new();
        }
        vec![ControlBatch {
            controls,
            missed,
            sentences: self.items.len() as u64,
        }]
    }
}
