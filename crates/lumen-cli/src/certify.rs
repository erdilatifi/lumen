use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use lumen_certify::{
    CERTIFICATE_FILE, Candidate, CertificateFile, CertifiedVerdict, MONITOR_FILE, Monitor,
    MonitorState, NaturalLine, Preset, RecordLine, RunDir, Sampling, Source, Unmonitored, build,
    issue, not_certifiable, progress, read_jsonl, rfc3339, sha256_hex, write_json, write_jsonl,
};
use lumen_core::config::CascadeConfig;
use lumen_core::types::LlmPolicy;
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
    pub policy: LlmPolicy,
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

pub fn issue_run(root: &Path, priors: &[PathBuf], generator: Option<&str>) -> Result<u8> {
    let dir = RunDir::new(root);
    let priors: Vec<RunDir> = priors.iter().map(RunDir::new).collect();
    let issued = issue(&dir, &priors, &rfc3339(lumen_core::now_ms()), generator)?;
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
    if dir.path(CERTIFICATE_FILE).exists() {
        let file = CertificateFile::load(&dir.path(CERTIFICATE_FILE))?;
        println!("certificate.json is issued");
        println!(
            "generator: {}",
            file.generator
                .as_deref()
                .unwrap_or("unrecorded (the proxy refuses it)")
        );
        println!("{}", monitor_line(&dir, lumen_core::now_ms())?);
    }
    Ok(0)
}

pub fn monitor_line(dir: &RunDir, now_ms: i64) -> Result<String> {
    let path = dir.path(MONITOR_FILE);
    if !path.exists() {
        return Ok("monitor: unmonitored (no monitor.json)".to_string());
    }
    let monitor = Monitor::load(&path)?;
    monitor.bind(&CertificateFile::load(&dir.path(CERTIFICATE_FILE))?)?;
    let state = match monitor.state(now_ms) {
        MonitorState::Unmonitored(Unmonitored::Stale { days, delay_days }) => format!(
            "unmonitored (stream stale: last batch {days:.1} days ago, stated delay {delay_days:.1} days)"
        ),
        MonitorState::Unmonitored(_) => "unmonitored (no labels yet)".to_string(),
        MonitorState::Healthy => format!(
            "healthy (labels {}, flagged {}, e-value {:.3}, alarm at e-value {:.3})",
            monitor.labels,
            monitor.flagged,
            monitor.e_value(),
            monitor.alarm_e_value()
        ),
        MonitorState::Alarm => {
            let alarm = monitor.alarm.as_ref().expect("alarm state has an alarm");
            format!(
                "alarm (at label {} on {}, e-value {:.3})",
                alarm.label,
                alarm.at,
                monitor.e_value()
            )
        }
    };
    Ok(format!(
        "monitor: {state}; θ₀ {:.4}, window {} labels, label rate {} per day stated, {:.2} observed",
        monitor.null_mean,
        monitor.window,
        monitor.label_rate,
        monitor.observed_rate(now_ms)
    ))
}

pub fn monitor_init(root: &Path, label_rate: f64) -> Result<u8> {
    let dir = RunDir::new(root);
    let path = dir.path(MONITOR_FILE);
    if path.exists() {
        bail!(
            "{} exists; a monitor is started once per certificate",
            path.display()
        );
    }
    let certificate = CertificateFile::load(&dir.path(CERTIFICATE_FILE))?;
    let monitor = Monitor::init(&certificate, label_rate, lumen_core::now_ms())?;
    monitor.save(&path)?;
    println!(
        "wrote {}: θ₀ {:.4}, alarm at e-value {:.3}, false-alarm bound {:.4}, detects θ = {:.4} within {} labels with probability {:.2}, about {:.1} days at {} labels per day",
        path.display(),
        monitor.null_mean,
        monitor.alarm_e_value(),
        monitor.false_alarm_bound,
        monitor.alternative,
        monitor.window,
        monitor.detection,
        monitor.delay_days,
        monitor.label_rate
    );
    Ok(0)
}

pub fn monitor_add(root: &Path, batch: &Path) -> Result<u8> {
    let dir = RunDir::new(root);
    let path = dir.path(MONITOR_FILE);
    let mut monitor = Monitor::load(&path)?;
    let now = lumen_core::now_ms();
    let added = monitor.add(&dir, &RunDir::new(batch), now)?.clone();
    monitor.save(&path)?;
    println!(
        "added {} observations ({} flagged) from {}",
        added.labels(),
        added.outcomes.matches('1').count(),
        batch.display()
    );
    if let Some(rate) = added.miss_rate().filter(|r| *r > monitor.miss_upper) {
        eprintln!(
            "warning: the batch missed {rate:.3} of its controls, above the certificate's bound {:.3}; the alarm may be late",
            monitor.miss_upper
        );
    }
    println!("{}", monitor_line(&dir, now)?);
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
        stdio: false,
        fail_on: Vec::new(),
        assurance: None,
        certificate: None,
        monitor: None,
        on_alarm: None,
        limits: verifying.limits,
    };
    let code = verify::run(
        args,
        &verifying.verifier_id,
        &verifying.models_dir,
        verifying.glossary.clone(),
        verifying.cascade.clone(),
        verifying.policy,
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
