use std::collections::HashMap;
use std::path::Path;

use lumen_verify::format::{Options, PassageInput, Summary, VerifierInfo};
use lumen_verify::{Report, Request, SentenceReport, VerdictName};

use crate::build::build;
use crate::error::CertifyError;
use crate::issue::{CertifiedVerdict, issue};
use crate::run::{Label, Labels, Preset, RunDir, Source, write_json, write_jsonl};
use crate::sample::{Candidate, Sampling, sample};

pub const REVIEWERS: [&str; 2] = ["sim-a", "sim-b"];
const SENTENCES: usize = 2;

#[derive(Debug, Clone)]
pub struct Trial {
    pub preset: Preset,
    pub answers: usize,
    pub unsupported: f64,
    pub misses: [f64; 2],
    pub seed: u64,
}

#[derive(Debug, Clone, Copy)]
struct Fact {
    support: f64,
    unsupported: bool,
}

pub fn run_trial(root: &Path, trial: &Trial) -> Result<CertifiedVerdict, CertifyError> {
    let mut rng = fastrand::Rng::with_seed(trial.seed);
    let mut facts = HashMap::new();
    let candidates = (0..2 * trial.answers)
        .map(|c| candidate(c, trial.unsupported, &mut rng, &mut facts))
        .collect();
    let sampling = Sampling {
        preset: trial.preset.clone(),
        seed: rng.u64(..),
        answers: Some(trial.answers),
        assurance: None,
    };
    let sampled = sample(&sampling, candidates, Vec::new(), Source::Memory, None)?;
    let dir = RunDir::new(root);
    let reports: Vec<Report> = sampled
        .requests
        .iter()
        .map(|r| report(r, &mut rng, &mut facts))
        .collect();
    write_json(&dir.path("run.json"), &sampled.run)?;
    write_jsonl(&dir.path("requests.jsonl"), &sampled.requests)?;
    write_jsonl(&dir.path("reports.jsonl"), &reports)?;
    let built = build(&dir)?;
    for (name, miss) in REVIEWERS.into_iter().zip(trial.misses) {
        let mut labels = Labels::new(name);
        for item in &built.items {
            let flagged = item
                .sentences
                .iter()
                .enumerate()
                .filter(|(_, text)| facts[text.as_str()].unsupported && rng.f64() >= miss)
                .map(|(index, _)| index)
                .collect();
            labels.items.insert(
                item.id.clone(),
                Label {
                    flagged,
                    seconds: 0.0,
                },
            );
        }
        dir.save_labels(&labels, &built.items)?;
    }
    Ok(issue(&dir, &[], "simulation", None)?.certificate.verdict)
}

fn candidate(
    c: usize,
    unsupported: f64,
    rng: &mut fastrand::Rng,
    facts: &mut HashMap<String, Fact>,
) -> Candidate {
    let sentences: Vec<String> = (0..SENTENCES)
        .map(|j| format!("Fact 7 holds for item {c} part {j}."))
        .collect();
    for text in &sentences {
        facts.insert(
            text.clone(),
            Fact {
                support: rng.f64(),
                unsupported: rng.f64() < unsupported,
            },
        );
    }
    let request = compose(c, &sentences);
    let report = report(&request, rng, facts);
    Candidate { request, report }
}

fn compose(c: usize, sentences: &[String]) -> Request {
    let mut answer = String::new();
    let mut spans = Vec::with_capacity(sentences.len());
    for sentence in sentences {
        if !answer.is_empty() {
            answer.push(' ');
        }
        let start = answer.len();
        answer.push_str(sentence);
        spans.push([start, answer.len()]);
    }
    Request {
        format: lumen_verify::FORMAT.to_string(),
        id: Some(format!("candidate-{c}")),
        question: Some(format!("What holds for item {c}?")),
        answer,
        passages: vec![PassageInput::Text(format!("Reference text for item {c}."))],
        answer_sentences: Some(spans),
        citations: Vec::new(),
        options: Options::default(),
    }
}

fn report(request: &Request, rng: &mut fastrand::Rng, facts: &mut HashMap<String, Fact>) -> Report {
    let spans = request.answer_sentences.clone().unwrap_or_default();
    let mut summary = Summary::default();
    let sentences = spans
        .iter()
        .enumerate()
        .map(|(index, &[start, end])| {
            let text = request.answer[start..end].to_string();
            let fact = *facts.entry(text.clone()).or_insert_with(|| Fact {
                support: rng.f64(),
                unsupported: true,
            });
            summary.add(VerdictName::Supported);
            SentenceReport {
                index,
                start,
                end,
                text,
                verdict: VerdictName::Supported,
                score: fact.support,
                probability: None,
                reasons: Vec::new(),
                evidence: Vec::new(),
                backend: None,
                signals: None,
            }
        })
        .collect();
    Report {
        format: lumen_verify::FORMAT.to_string(),
        id: request.id.clone(),
        verifier: VerifierInfo {
            name: "lumen-verify".to_string(),
            version: "simulation".to_string(),
            backend: "simulated".to_string(),
            backend_sha256: None,
            calibration: None,
            mode: "simulated".to_string(),
            uncertain_margin: 0.0,
            assurance: None,
            escalation: None,
        },
        status: VerdictName::Supported,
        sentences,
        summary,
        verified_text: request.answer.clone(),
        certificate: None,
    }
}
