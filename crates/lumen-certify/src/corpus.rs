use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

use lumen_stats::corpus::{CorpusVerdict, Model, Reading, pilot_grid, reading_order, standardize};
use lumen_stats::{
    Answer, Certificate, ControlBatch, ControlTier, Sentence, StatsError, certify, miss_bound,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::binding::{canonical_json, sha256_hex};
use crate::error::CertifyError;
use crate::issue::{ASSUMPTION, CertifiedVerdict, MissInfo, StepInfo, TierBound, tiers};
use crate::judgement::{Judgement, Ledger, Purpose, Spent, claim_key};
use crate::lifecycle::{CertificateState, Lifecycle, Setup, Snapshot};
use crate::monitor::CERTIFICATE_FILE;
use crate::run::{Preset, Tier, check_reviewer, read_json, read_jsonl, write_json, write_jsonl};

pub const CORPUS_RUN_FORMAT: &str = "lumen-corpus-run/1";
pub const CORPUS_CERTIFICATE_FORMAT: &str = "lumen-corpus-certificate/1";
pub const CLAIMS_FILE: &str = "claims.jsonl";
pub const ITEMS_FILE: &str = "items.jsonl";
pub const JUDGEMENTS_FILE: &str = "judgements.jsonl";
const RUN_FILE: &str = "run.json";
const CORPUS_FILE: &str = "corpus.json";
const READS_FILE: &str = "reads.jsonl";
const SCORES_FILE: &str = "scores.f32";
const REVIEWERS: usize = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimLine {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    pub purpose: Purpose,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<Tier>,
}

impl ClaimLine {
    pub fn key(&self) -> String {
        claim_key(&self.text)
    }

    fn answer(&self) -> String {
        match &self.answer {
            Some(answer) => format!("answer {answer}"),
            None => self.key(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimItem {
    pub claim: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorpusRun {
    pub format: String,
    pub name: String,
    pub collection: String,
    pub preset: Preset,
    pub budget: usize,
    pub setup: Setup,
    pub corpus_sha256: String,
    pub claims_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadLine {
    pub claim: String,
    pub order: Vec<usize>,
    pub flag_at: Option<usize>,
}

impl ReadLine {
    pub fn read<E>(
        claim: &str,
        scores: &[f32],
        budget: usize,
        mut flags: impl FnMut(usize) -> Result<bool, E>,
    ) -> Result<Self, E> {
        let wide: Vec<f64> = scores.iter().map(|&s| f64::from(s)).collect();
        let order = reading_order(&wide, budget);
        let mut flag_at = None;
        for (at, &passage) in order.iter().enumerate() {
            if flags(passage)? {
                flag_at = Some(at);
                break;
            }
        }
        Ok(Self {
            claim: claim.to_string(),
            order,
            flag_at,
        })
    }

    fn sentence(&self, reading: &Reading, contradicted: bool) -> Result<Sentence, CertifyError> {
        if reading.order() != self.order {
            return Err(CertifyError::Corpus(format!(
                "the reads of claim {} do not follow its scores",
                self.claim
            )));
        }
        let flagged = self.flag_at.map(|at| self.order[at]);
        Ok(reading.calibration_sentence(|p| flagged == Some(p), contradicted))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingModel {
    pub mu: f64,
    pub prior: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorpusCounts {
    pub passages: usize,
    pub pilot: usize,
    pub claims: usize,
    pub answers: usize,
    pub contradicted_answers: usize,
    pub controls: [u64; 2],
    pub missed: [u64; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorpusCertificate {
    pub format: String,
    pub name: String,
    pub collection: String,
    pub preset: Preset,
    pub verdict: CertifiedVerdict,
    pub target: f64,
    pub miss: MissInfo,
    pub sequence: Vec<StepInfo>,
    pub model: ReadingModel,
    pub budget: usize,
    pub counts: CorpusCounts,
    pub setup: Setup,
    pub corpus_sha256: String,
    pub evidence_sha256: String,
    pub reviewers: Vec<String>,
    pub judgements: Vec<Spent>,
    pub issued_at: String,
    pub certificate_sha256: String,
    pub lifecycle: Lifecycle,
    pub lifecycle_sha256: String,
}

impl CorpusCertificate {
    fn digest(&self) -> String {
        let mut value = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Value::Object(map) = &mut value {
            for field in ["certificate_sha256", "lifecycle", "lifecycle_sha256"] {
                map.remove(field);
            }
        }
        sha256_hex(canonical_json(&value).as_bytes())
    }

    fn lifecycle_digest(&self) -> String {
        let value = serde_json::to_value(&self.lifecycle).unwrap_or(Value::Null);
        sha256_hex(format!("{}\n{}", self.certificate_sha256, canonical_json(&value)).as_bytes())
    }

    pub fn state(&self) -> CertificateState {
        self.lifecycle.state
    }

    pub fn threshold(&self) -> Result<f64, CertifyError> {
        self.lifecycle.check_usable()?;
        match self.verdict {
            CertifiedVerdict::Certified { threshold, .. } => Ok(threshold),
            CertifiedVerdict::NotCertifiable { certifiable_alpha } => {
                Err(CertifyError::NotCertifiable(crate::not_certifiable(
                    self.preset.alpha,
                    certifiable_alpha,
                )))
            }
        }
    }

    fn reading(&self, scores: &[f32]) -> Result<Reading, CertifyError> {
        let model = Model::new(self.model.mu, self.model.prior)?;
        Ok(model.reading(&standardized(scores)?, self.budget)?)
    }

    pub fn check(
        &self,
        scores: &[f32],
        flags: impl FnMut(usize) -> bool,
    ) -> Result<CorpusVerdict, CertifyError> {
        let threshold = self.threshold()?;
        Ok(self.reading(scores)?.check(threshold, flags))
    }

    fn observe(
        &mut self,
        claims: &[ClaimLine],
        reads: &[(ReadLine, Vec<f32>)],
        judgements: &[Judgement],
        now_ms: i64,
    ) -> Result<usize, CertifyError> {
        let threshold = self.threshold()?;
        let judged = Judged::new(claims, judgements)?;
        let mut sentences = Vec::with_capacity(claims.len());
        for (claim, (read, scores)) in claims.iter().zip(reads) {
            let key = claim.key();
            if key != read.claim {
                return Err(CertifyError::Corpus(format!(
                    "claim {key} has the reads of claim {}",
                    read.claim
                )));
            }
            let reading = self.reading(scores)?;
            sentences.push((claim, read.sentence(&reading, judged.contradicted(&key))?));
        }
        if sentences.len() != claims.len() {
            return Err(CertifyError::Corpus("a claim has no reads".into()));
        }
        let outcomes: Vec<bool> = grouped(sentences)
            .iter()
            .filter_map(|answer| answer.outcome(threshold))
            .collect();
        let keys = claims.iter().map(ClaimLine::key).collect();
        self.lifecycle.observe(keys, &outcomes, now_ms)?;
        Ok(outcomes.len())
    }
}

#[derive(Debug, Clone)]
pub struct CorpusDir {
    root: PathBuf,
    name: String,
}

impl CorpusDir {
    pub fn new(root: impl Into<PathBuf>, name: &str) -> Result<Self, CertifyError> {
        let slug = (1..=32).contains(&name.len())
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !slug {
            return Err(CertifyError::Corpus(format!(
                "name {name:?} must match [a-z0-9-]{{1,32}}"
            )));
        }
        Ok(Self {
            root: root.into(),
            name: name.to_string(),
        })
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.root.join(&self.name).join(file)
    }

    pub fn run(&self) -> Result<CorpusRun, CertifyError> {
        let run: CorpusRun = read_json(&self.path(RUN_FILE))?;
        if run.format != CORPUS_RUN_FORMAT {
            return Err(CertifyError::Format {
                expected: CORPUS_RUN_FORMAT,
                found: run.format,
            });
        }
        Ok(run)
    }

    fn corpus(&self, sha256: &str) -> Result<Snapshot, CertifyError> {
        let corpus: Snapshot = read_json(&self.path(CORPUS_FILE))?;
        if corpus.sha256() != sha256 {
            return Err(CertifyError::Corpus(format!(
                "{} is not the corpus of this run",
                self.path(CORPUS_FILE).display()
            )));
        }
        Ok(corpus)
    }

    fn ledger(&self, outside: &Ledger) -> Result<Ledger, CertifyError> {
        let mut ledger = outside.clone();
        let mut names = Vec::new();
        if self.root.exists() {
            for entry in fs::read_dir(&self.root).map_err(CertifyError::io(&self.root))? {
                let entry = entry.map_err(CertifyError::io(&self.root))?;
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        names.sort();
        for name in names {
            let Ok(other) = Self::new(&self.root, &name) else {
                continue;
            };
            let holder = format!("certificate {name}");
            if other.path(CERTIFICATE_FILE).exists() {
                let file = other.certificate()?;
                for spent in &file.judgements {
                    ledger.hold(&spent.claim, spent.purpose, &holder);
                }
                for claim in file.lifecycle.drift.iter().flat_map(|b| &b.claims) {
                    ledger.hold(claim, Purpose::Evaluation, &holder);
                }
            } else if name != self.name && other.path(CLAIMS_FILE).exists() {
                let claims: Vec<ClaimLine> = read_jsonl(&other.path(CLAIMS_FILE))?;
                for claim in claims {
                    ledger.hold(&claim.key(), claim.purpose, &holder);
                }
            }
        }
        Ok(ledger)
    }

    fn spend(&self, claims: &[ClaimLine], outside: &Ledger) -> Result<(), CertifyError> {
        let mut ledger = self.ledger(outside)?;
        let holder = format!("certificate {}", self.name);
        claims
            .iter()
            .try_for_each(|c| ledger.spend(&c.key(), c.purpose, &holder))
    }

    pub fn start(
        &self,
        run: &CorpusRun,
        corpus: &Snapshot,
        claims: &[ClaimLine],
        outside: &Ledger,
        mut read: impl FnMut(&ClaimLine) -> Result<(ReadLine, Vec<f32>), CertifyError>,
    ) -> Result<usize, CertifyError> {
        if self.path(RUN_FILE).exists() || self.path(CERTIFICATE_FILE).exists() {
            return Err(CertifyError::Corpus(format!(
                "{} exists; every certificate needs its own name and its own judgements",
                self.path("").display()
            )));
        }
        self.spend(claims, outside)?;
        check_claims(claims)?;
        let folder = self.path("");
        fs::create_dir_all(&folder).map_err(CertifyError::io(&folder))?;
        write_jsonl(&self.path(CLAIMS_FILE), claims)?;
        write_json(&self.path(CORPUS_FILE), corpus)?;
        let scores_path = self.path(SCORES_FILE);
        let mut matrix = std::io::BufWriter::new(
            fs::File::create(&scores_path).map_err(CertifyError::io(&scores_path))?,
        );
        let mut reads = Vec::new();
        for claim in claims.iter().filter(|c| c.control.is_none()) {
            let (line, scores) = read(claim)?;
            if scores.len() != corpus.len() {
                return Err(CertifyError::Corpus(format!(
                    "{} scores for {} passages",
                    scores.len(),
                    corpus.len()
                )));
            }
            for score in &scores {
                matrix
                    .write_all(&score.to_le_bytes())
                    .map_err(CertifyError::io(&scores_path))?;
            }
            reads.push(line);
        }
        matrix.flush().map_err(CertifyError::io(&scores_path))?;
        write_jsonl(&self.path(READS_FILE), &reads)?;
        let mut items: Vec<ClaimItem> = claims
            .iter()
            .map(|c| ClaimItem {
                claim: c.key(),
                text: c.text.clone(),
            })
            .collect();
        items.sort_by(|a, b| a.claim.cmp(&b.claim));
        write_jsonl(&self.path(ITEMS_FILE), &items)?;
        write_json(&self.path(RUN_FILE), run)?;
        Ok(items.len())
    }

    pub fn issue(
        &self,
        outside: &Ledger,
        issued_at: &str,
    ) -> Result<CorpusCertificate, CertifyError> {
        if self.path(CERTIFICATE_FILE).exists() {
            return Err(CertifyError::Corpus(format!(
                "{} exists; its judgements are spent, so a new certificate needs a new name and new judgements",
                self.path(CERTIFICATE_FILE).display()
            )));
        }
        let run = self.run()?;
        let corpus = self.corpus(&run.corpus_sha256)?;
        let claims: Vec<ClaimLine> = read_jsonl(&self.path(CLAIMS_FILE))?;
        if claims_sha256(&claims)? != run.claims_sha256 {
            return Err(CertifyError::Corpus(
                "claims.jsonl changed after the claims were read".into(),
            ));
        }
        self.spend(&claims, outside)?;
        check_claims(&claims)?;
        let judgements: Vec<Judgement> = read_jsonl(&self.path(JUDGEMENTS_FILE))?;
        let judged = Judged::new(&claims, &judgements)?;
        let evidence = Evidence {
            run: &run,
            corpus: &corpus,
            claims: &claims,
            judged: &judged,
        };
        let mut file =
            evidence.certify(&self.path(READS_FILE), &self.path(SCORES_FILE), issued_at)?;
        file.evidence_sha256 = self.evidence_sha256()?;
        file.certificate_sha256 = file.digest();
        self.save(&mut file)?;
        Ok(file)
    }

    fn evidence_sha256(&self) -> Result<String, CertifyError> {
        let mut hashes = String::new();
        for name in [CLAIMS_FILE, READS_FILE, SCORES_FILE, JUDGEMENTS_FILE] {
            let path = self.path(name);
            let bytes = fs::read(&path).map_err(CertifyError::io(&path))?;
            hashes.push_str(&sha256_hex(&bytes));
        }
        Ok(sha256_hex(hashes.as_bytes()))
    }

    fn save(&self, file: &mut CorpusCertificate) -> Result<(), CertifyError> {
        file.lifecycle_sha256 = file.lifecycle_digest();
        write_json(&self.path(CERTIFICATE_FILE), file)
    }

    pub fn certificate(&self) -> Result<CorpusCertificate, CertifyError> {
        let path = self.path(CERTIFICATE_FILE);
        let file: CorpusCertificate = read_json(&path)?;
        if file.format != CORPUS_CERTIFICATE_FORMAT {
            return Err(CertifyError::Format {
                expected: CORPUS_CERTIFICATE_FORMAT,
                found: file.format,
            });
        }
        for (field, holds) in [
            (
                "certificate_sha256",
                file.digest() == file.certificate_sha256,
            ),
            (
                "lifecycle_sha256",
                file.lifecycle_digest() == file.lifecycle_sha256,
            ),
        ] {
            if !holds {
                return Err(CertifyError::Certificate(format!(
                    "{} does not match its {field}",
                    path.display()
                )));
            }
        }
        Ok(file)
    }

    pub fn check_watch(&self, claims: &[ClaimLine], outside: &Ledger) -> Result<(), CertifyError> {
        self.certificate()?.threshold()?;
        check_watch_claims(claims)?;
        self.spend(claims, outside)
    }

    pub fn watch(
        &self,
        claims: &[ClaimLine],
        reads: &[(ReadLine, Vec<f32>)],
        judgements: &[Judgement],
        outside: &Ledger,
        now_ms: i64,
    ) -> Result<(CorpusCertificate, usize), CertifyError> {
        self.check_watch(claims, outside)?;
        let mut file = self.certificate()?;
        let labels = file.observe(claims, reads, judgements, now_ms)?;
        self.save(&mut file)?;
        Ok((file, labels))
    }

    pub fn review(
        &self,
        running: &Setup,
        corpus: &Snapshot,
        now_ms: i64,
    ) -> Result<CorpusCertificate, CertifyError> {
        let mut file = self.certificate()?;
        if file.state() == CertificateState::Withdrawn {
            return Ok(file);
        }
        let issued = self.corpus(&file.corpus_sha256)?;
        file.lifecycle
            .review((&file.setup, &issued), (running, corpus), now_ms);
        self.save(&mut file)?;
        Ok(file)
    }
}

pub fn claims_sha256(claims: &[ClaimLine]) -> Result<String, CertifyError> {
    Ok(sha256_hex(
        canonical_json(&serde_json::to_value(claims)?).as_bytes(),
    ))
}

fn check_watch_claims(claims: &[ClaimLine]) -> Result<(), CertifyError> {
    if claims
        .iter()
        .any(|c| c.purpose != Purpose::Evaluation || c.control.is_some())
    {
        return Err(CertifyError::Corpus(
            "a watched claim needs the purpose evaluation and no control".into(),
        ));
    }
    Ok(())
}

fn check_claims(claims: &[ClaimLine]) -> Result<(), CertifyError> {
    let refuse = |message: String| Err(CertifyError::Corpus(message));
    let mut answers: BTreeMap<String, Purpose> = BTreeMap::new();
    for claim in claims {
        if !matches!(claim.purpose, Purpose::Calibration | Purpose::Certificate) {
            return refuse(format!(
                "claim {:?} has the purpose {}; a certificate is issued from calibration and certificate claims",
                claim.text, claim.purpose
            ));
        }
        if claim.control.is_some() && claim.purpose != Purpose::Certificate {
            return refuse(format!(
                "control {:?} needs the purpose certificate",
                claim.text
            ));
        }
        let first = *answers.entry(claim.answer()).or_insert(claim.purpose);
        if first != claim.purpose {
            return refuse(format!(
                "answer {:?} has claims for {first} and for {}",
                claim.answer, claim.purpose
            ));
        }
    }
    Ok(())
}

fn standardized(scores: &[f32]) -> Result<Vec<f64>, CertifyError> {
    let wide: Vec<f64> = scores.iter().map(|&s| f64::from(s)).collect();
    Ok(standardize(&wide)?)
}

fn grouped(sentences: Vec<(&ClaimLine, Sentence)>) -> Vec<Answer> {
    let mut at: BTreeMap<String, usize> = BTreeMap::new();
    let mut answers: Vec<Answer> = Vec::new();
    for (claim, sentence) in sentences {
        let index = *at.entry(claim.answer()).or_insert_with(|| {
            answers.push(Answer {
                sentences: Vec::new(),
            });
            answers.len() - 1
        });
        answers[index].sentences.push(sentence);
    }
    answers
}

struct Judged<'a> {
    reviewers: Vec<String>,
    by_claim: BTreeMap<&'a str, Vec<&'a Judgement>>,
}

impl<'a> Judged<'a> {
    fn new(claims: &[ClaimLine], judgements: &'a [Judgement]) -> Result<Self, CertifyError> {
        let known: BTreeSet<String> = claims.iter().map(ClaimLine::key).collect();
        let mut reviewers = BTreeSet::new();
        let mut by_claim: BTreeMap<&str, Vec<&Judgement>> = BTreeMap::new();
        for judgement in judgements {
            check_reviewer(&judgement.reviewer)?;
            if !known.contains(&judgement.claim) {
                return Err(CertifyError::UnknownItem(judgement.claim.clone()));
            }
            reviewers.insert(judgement.reviewer.clone());
            let given = by_claim.entry(&judgement.claim).or_default();
            if given.iter().any(|j| j.reviewer == judgement.reviewer) {
                return Err(CertifyError::Corpus(format!(
                    "{} judged claim {} twice",
                    judgement.reviewer, judgement.claim
                )));
            }
            given.push(judgement);
        }
        if reviewers.len() != REVIEWERS {
            return Err(CertifyError::ReviewerCount(reviewers.len()));
        }
        for reviewer in &reviewers {
            let done = judgements
                .iter()
                .filter(|j| &j.reviewer == reviewer)
                .count();
            if done < known.len() {
                return Err(CertifyError::Unfinished {
                    reviewer: reviewer.clone(),
                    left: known.len() - done,
                });
            }
        }
        Ok(Self {
            reviewers: reviewers.into_iter().collect(),
            by_claim,
        })
    }

    fn contradicted(&self, claim: &str) -> bool {
        self.by_claim
            .get(claim)
            .is_some_and(|js| js.iter().any(|j| j.contradicted))
    }

    fn passages(&self, claim: &str) -> impl Iterator<Item = &str> {
        self.by_claim
            .get(claim)
            .into_iter()
            .flatten()
            .filter(|j| j.contradicted)
            .filter_map(|j| j.passage.as_deref())
    }
}

struct Evidence<'a> {
    run: &'a CorpusRun,
    corpus: &'a Snapshot,
    claims: &'a [ClaimLine],
    judged: &'a Judged<'a>,
}

impl Evidence<'_> {
    fn certify(
        &self,
        reads: &Path,
        scores: &Path,
        issued_at: &str,
    ) -> Result<CorpusCertificate, CertifyError> {
        let reads: Vec<ReadLine> = read_jsonl(reads)?;
        let read_claims: Vec<&ClaimLine> =
            self.claims.iter().filter(|c| c.control.is_none()).collect();
        if reads.len() != read_claims.len()
            || reads
                .iter()
                .zip(&read_claims)
                .any(|(r, c)| r.claim != c.key())
        {
            return Err(CertifyError::Corpus(
                "reads.jsonl does not match claims.jsonl".into(),
            ));
        }
        let plan = self.run.preset.plan()?;
        let batches = Tier::ALL.map(|tier| self.controls(tier));
        let tiers = tiers(batches);
        let miss = miss_bound(&tiers, plan.delta / 4.0).map_err(too_few)?;
        let model = self.fit(&read_claims, scores)?;
        let (pilot, sample) = self.answers(model, &read_claims, &reads, scores)?;
        let support: Vec<f64> = pilot
            .iter()
            .map(|a| a.sentences.iter().map(|s| s.support).fold(0.0, f64::max))
            .collect();
        let target = plan.alpha * (1.0 - miss.upper);
        let certificate = pilot_grid(plan, &support, sample.len(), miss.upper)?
            .map(|grid| certify(plan, &grid, &sample, &tiers))
            .transpose()
            .map_err(too_few)?;
        let verdict = certificate.as_ref().map_or(
            CertifiedVerdict::NotCertifiable {
                certifiable_alpha: None,
            },
            |c| c.verdict.into(),
        );
        let bound = certificate
            .as_ref()
            .and_then(|c| c.sequence.chosen())
            .and_then(|step| step.upper)
            .unwrap_or(1.0);
        let mut lifecycle = Lifecycle::new(bound, target, self.corpus.len(), issued_at);
        if let CertifiedVerdict::NotCertifiable { .. } = verdict {
            lifecycle.withdraw(
                vec![format!("not certifiable at α = {}", plan.alpha)],
                issued_at,
            );
        }
        let per_tier: Vec<TierBound> = tiers
            .iter()
            .zip(miss.per_tier)
            .map(|(tier, upper)| tier_bound(tier, upper))
            .collect();
        Ok(CorpusCertificate {
            format: CORPUS_CERTIFICATE_FORMAT.to_string(),
            name: self.run.name.clone(),
            collection: self.run.collection.clone(),
            preset: self.run.preset.clone(),
            verdict,
            target,
            sequence: certificate.as_ref().map_or_else(Vec::new, steps),
            model: ReadingModel {
                mu: model.mu(),
                prior: model.prior(),
            },
            budget: self.run.budget,
            counts: CorpusCounts {
                passages: self.corpus.len(),
                pilot: pilot.len(),
                claims: self.claims.len(),
                answers: sample.len(),
                contradicted_answers: sample
                    .iter()
                    .filter(|a| a.sentences.iter().any(|s| s.flagged))
                    .count(),
                controls: [per_tier[0].controls, per_tier[1].controls],
                missed: [per_tier[0].missed, per_tier[1].missed],
            },
            miss: MissInfo {
                upper: miss.upper,
                binding_tier: per_tier[miss.binding_tier].name.clone(),
                per_tier,
                assumption: ASSUMPTION.to_string(),
            },
            setup: self.run.setup.clone(),
            corpus_sha256: self.run.corpus_sha256.clone(),
            evidence_sha256: String::new(),
            reviewers: self.judged.reviewers.clone(),
            judgements: self
                .claims
                .iter()
                .map(|c| Spent {
                    claim: c.key(),
                    purpose: c.purpose,
                })
                .collect(),
            issued_at: issued_at.to_string(),
            certificate_sha256: String::new(),
            lifecycle,
            lifecycle_sha256: String::new(),
        })
    }

    fn controls(&self, tier: Tier) -> Vec<ControlBatch> {
        let of_tier: Vec<&ClaimLine> = self
            .claims
            .iter()
            .filter(|c| c.control == Some(tier))
            .collect();
        if of_tier.is_empty() {
            return Vec::new();
        }
        vec![ControlBatch {
            controls: of_tier.len() as u64,
            missed: of_tier
                .iter()
                .filter(|c| !self.judged.contradicted(&c.key()))
                .count() as u64,
            sentences: self
                .claims
                .iter()
                .filter(|c| c.purpose == Purpose::Certificate)
                .count() as u64,
        }]
    }

    fn rows(&self, path: &Path) -> Result<Rows, CertifyError> {
        Ok(Rows {
            path: path.to_path_buf(),
            file: BufReader::new(fs::File::open(path).map_err(CertifyError::io(path))?),
            width: self.corpus.len(),
        })
    }

    fn fit(&self, claims: &[&ClaimLine], scores: &Path) -> Result<Model, CertifyError> {
        let columns: BTreeMap<&str, usize> = self
            .corpus
            .0
            .keys()
            .enumerate()
            .map(|(at, key)| (key.as_str(), at))
            .collect();
        let mut rows = self.rows(scores)?;
        let mut found = Vec::new();
        let mut pilot = 0;
        for claim in claims {
            let scores = rows.next()?;
            if claim.purpose != Purpose::Calibration {
                continue;
            }
            pilot += 1;
            let key = claim.key();
            if !self.judged.contradicted(&key) {
                continue;
            }
            let scores = standardized(&scores)?;
            let mut lowest = f64::INFINITY;
            for passage in self.judged.passages(&key) {
                let at = columns.get(passage).ok_or_else(|| {
                    CertifyError::Corpus(format!("no passage {passage} in the corpus"))
                })?;
                lowest = lowest.min(scores[*at]);
            }
            if lowest.is_infinite() {
                return Err(CertifyError::Corpus(format!(
                    "calibration claim {key} is contradicted, but no reviewer names the passage"
                )));
            }
            found.push(lowest);
        }
        Ok(Model::fit(&found, pilot)?)
    }

    fn answers(
        &self,
        model: Model,
        claims: &[&ClaimLine],
        reads: &[ReadLine],
        scores: &Path,
    ) -> Result<(Vec<Answer>, Vec<Answer>), CertifyError> {
        let mut rows = self.rows(scores)?;
        let (mut pilot, mut sample) = (Vec::new(), Vec::new());
        for (&claim, read) in claims.iter().zip(reads) {
            let reading = model.reading(&standardized(&rows.next()?)?, self.run.budget)?;
            let sentence = read.sentence(&reading, self.judged.contradicted(&read.claim))?;
            match claim.purpose {
                Purpose::Calibration => pilot.push((claim, sentence)),
                _ => sample.push((claim, sentence)),
            }
        }
        Ok((grouped(pilot), grouped(sample)))
    }
}

struct Rows {
    path: PathBuf,
    file: BufReader<fs::File>,
    width: usize,
}

impl Rows {
    fn next(&mut self) -> Result<Vec<f32>, CertifyError> {
        let mut bytes = vec![0; 4 * self.width];
        self.file
            .read_exact(&mut bytes)
            .map_err(CertifyError::io(&self.path))?;
        Ok(bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| f32::from_le_bytes(b))
            .collect())
    }
}

fn too_few(e: StatsError) -> CertifyError {
    match e {
        StatsError::TooFewControls { tier, have, need } => CertifyError::TooFewControls {
            tier,
            have,
            more: need - have,
        },
        other => CertifyError::Stats(other),
    }
}

fn tier_bound(tier: &ControlTier, upper: f64) -> TierBound {
    TierBound {
        name: tier.name.clone(),
        controls: tier.batches.iter().map(|b| b.controls).sum(),
        missed: tier.batches.iter().map(|b| b.missed).sum(),
        upper,
    }
}

fn steps(certificate: &Certificate) -> Vec<StepInfo> {
    certificate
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
        .collect()
}
