use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use lumen_certify::{
    Candidate, CertifiedVerdict, NaturalLine, Preset, RecordLine, RunDir, Sampling, Source, build,
    issue, not_certifiable, progress, read_jsonl, sha256_hex, write_json, write_jsonl,
};
use lumen_core::config::CascadeConfig;
use lumen_store::Store;
use lumen_verify::format::{Options, PassageInput};
use lumen_verify::typed::Glossary;
use lumen_verify::{Limits, Report, Request};

use crate::verify;

const CANDIDATES: &str = "candidates.requests.jsonl";
const CANDIDATE_REPORTS: &str = "candidates.reports.jsonl";

pub struct Verifying {
    pub verifier_id: String,
    pub models_dir: PathBuf,
    pub glossary: Arc<Glossary>,
    pub cascade: CascadeConfig,
    pub limits: Limits,
}

pub enum Origin {
    Collection(String),
    Log(PathBuf),
}

pub struct SampleArgs {
    pub out: PathBuf,
    pub origin: Origin,
    pub natural: Option<PathBuf>,
    pub preset: String,
    pub seed: Option<u64>,
    pub answers: Option<usize>,
    pub assurance: Option<String>,
}

pub async fn sample(args: SampleArgs, store: Option<&Store>, verifying: Verifying) -> Result<u8> {
    let preset = Preset::named(&args.preset)
        .with_context(|| format!("unknown preset {}; use certified or high", args.preset))?;
    std::fs::create_dir_all(&args.out)?;
    let dir = RunDir::new(&args.out);
    let (candidates, source) = match &args.origin {
        Origin::Collection(name) => {
            let store = store.context("a collection needs the data directory")?;
            let requests = trace_requests(store, name, args.assurance.as_deref())?;
            let reports =
                match check(&dir, &requests, CANDIDATES, CANDIDATE_REPORTS, &verifying).await? {
                    Ok(reports) => reports,
                    Err(code) => return Ok(code),
                };
            let candidates = requests
                .into_iter()
                .zip(reports)
                .map(|(request, report)| Candidate { request, report })
                .collect();
            (candidates, Source::Collection { name: name.clone() })
        }
        Origin::Log(path) => {
            let lines: Vec<RecordLine> = read_jsonl(path)?;
            let candidates = lines
                .into_iter()
                .map(|line| Candidate {
                    request: line.request,
                    report: line.report,
                })
                .collect();
            (
                candidates,
                Source::Log {
                    path: path.display().to_string(),
                    sha256: file_sha256(path)?,
                },
            )
        }
    };
    let (naturals, natural_source) = match &args.natural {
        Some(path) => {
            let lines: Vec<NaturalLine> = read_jsonl(path)?;
            let source = Source::Natural {
                path: path.display().to_string(),
                sha256: file_sha256(path)?,
            };
            (lines, Some(source))
        }
        None => (Vec::new(), None),
    };
    let sampling = Sampling {
        preset,
        seed: args
            .seed
            .unwrap_or_else(|| lumen_core::now_ms().unsigned_abs()),
        answers: args.answers,
        assurance: args.assurance,
    };
    let sampled = lumen_certify::sample(&sampling, candidates, naturals, source, natural_source)?;
    write_json(&dir.path("run.json"), &sampled.run)?;
    write_jsonl(&dir.path("requests.jsonl"), &sampled.requests)?;
    eprintln!(
        "sampled {} answers and {} control donors into {}; next: lumen certify build {}",
        sampled.run.answers,
        sampled.run.donors,
        args.out.display(),
        args.out.display()
    );
    Ok(0)
}

pub async fn build_run(root: &Path, verifying: Verifying) -> Result<u8> {
    let dir = RunDir::new(root);
    let requests = dir.requests()?;
    if let Err(code) = check(
        &dir,
        &requests,
        "requests.jsonl",
        "reports.jsonl",
        &verifying,
    )
    .await?
    {
        return Ok(code);
    }
    let built = build(&dir)?;
    eprintln!(
        "built {} blind items; label them with lumen serve --certify {}",
        built.items.len(),
        root.display()
    );
    Ok(0)
}

pub fn issue_run(root: &Path, priors: &[PathBuf]) -> Result<u8> {
    let dir = RunDir::new(root);
    let priors: Vec<RunDir> = priors.iter().map(RunDir::new).collect();
    let issued = issue(&dir, &priors, &rfc3339(lumen_core::now_ms()))?;
    let file = &issued.certificate;
    match file.verdict {
        CertifiedVerdict::Certified {
            threshold,
            released_share,
        } => println!(
            "certified at α = {}, δ = {}: threshold {threshold:.2}, {:.1}% of answers released; certificate {}",
            file.preset.alpha,
            file.preset.delta,
            100.0 * released_share,
            file.certificate_sha256
        ),
        CertifiedVerdict::NotCertifiable { certifiable_alpha } => {
            println!("{}", not_certifiable(file.preset.alpha, certifiable_alpha));
        }
    }
    eprintln!(
        "{} disagreements written to {}",
        issued.disagreements.len(),
        dir.path("disagreements.jsonl").display()
    );
    Ok(0)
}

pub fn status(root: &Path) -> Result<u8> {
    let dir = RunDir::new(root);
    for p in progress(&dir)? {
        let pace = if p.done > 0 {
            p.seconds / p.done as f64
        } else {
            0.0
        };
        println!(
            "{}: {}/{} items, {:.1} s per item",
            p.reviewer, p.done, p.total, pace
        );
    }
    if dir.path("certificate.json").exists() {
        println!("certificate.json is issued");
    }
    Ok(0)
}

async fn check(
    dir: &RunDir,
    requests: &[Request],
    input: &str,
    output: &str,
    verifying: &Verifying,
) -> Result<std::result::Result<Vec<Report>, u8>> {
    let input = dir.path(input);
    if !input.exists() {
        write_jsonl(&input, requests)?;
    }
    let out = dir.path(output);
    let args = verify::Args {
        input: Some(input.display().to_string()),
        answer: None,
        passages: Vec::new(),
        question: None,
        map: Vec::new(),
        out: Some(out.clone()),
        json: false,
        fail_on: Vec::new(),
        assurance: None,
        certificate: None,
        limits: verifying.limits,
    };
    let code = verify::run(
        args,
        &verifying.verifier_id,
        &verifying.models_dir,
        verifying.glossary.clone(),
        verifying.cascade.clone(),
    )
    .await?;
    if code != 0 {
        return Ok(Err(code));
    }
    let reports: Vec<Report> = read_jsonl(&out)?;
    if reports.len() != requests.len() {
        bail!("{} reports for {} requests", reports.len(), requests.len());
    }
    Ok(Ok(reports))
}

fn trace_requests(store: &Store, name: &str, assurance: Option<&str>) -> Result<Vec<Request>> {
    let collection = store
        .collection(name)?
        .with_context(|| format!("no collection named {name}"))?;
    let mut requests = Vec::new();
    for summary in store.traces(Some(&collection.id), usize::MAX)? {
        let Some(trace) = store.trace(&summary.id)? else {
            continue;
        };
        let Some(answer) = trace
            .answer
            .filter(|a| !trace.abstained && !a.trim().is_empty())
        else {
            continue;
        };
        requests.push(Request {
            format: lumen_verify::FORMAT.to_string(),
            id: Some(trace.id),
            question: Some(trace.query),
            answer,
            passages: trace
                .sources
                .into_iter()
                .map(|s| PassageInput::Text(s.text))
                .collect(),
            answer_sentences: None,
            citations: Vec::new(),
            options: Options {
                assurance: assurance.map(str::to_string),
                ..Options::default()
            },
        });
    }
    Ok(requests)
}

fn file_sha256(path: &Path) -> Result<String> {
    Ok(sha256_hex(&std::fs::read(path)?))
}

fn rfc3339(ms: i64) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_utc_rfc3339() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_764_414_245_000), "2025-11-29T11:04:05Z");
        assert_eq!(rfc3339(951_782_400_000), "2000-02-29T00:00:00Z");
    }
}
