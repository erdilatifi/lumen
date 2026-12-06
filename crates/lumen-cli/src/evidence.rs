use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use clap::Subcommand;
use lumen_certify::CertificateFile;
use lumen_core::temporal::{iso_time, parse_time};
use lumen_core::text::normalize;
use lumen_verify::contract::Record;
use lumen_verify::otel;
use lumen_verify::recheck::{self, Finding, Staleness};
use lumen_verify::{Report, Request};
use serde::de::DeserializeOwned;

#[derive(Subcommand)]
pub enum EvidenceAction {
    #[command(about = "Build lumen-evidence/0.1 records from verify requests and their reports")]
    Record {
        #[arg(
            long,
            help = "Verify requests, one JSON object or JSONL; - reads stdin"
        )]
        request: String,
        #[arg(long, help = "Verify reports in the same order as the requests")]
        report: PathBuf,
        #[arg(
            long,
            help = "certificate.json the reports were released under; a different certificate is refused"
        )]
        certificate: Option<PathBuf>,
        #[arg(long, help = "RFC 3339 time to stamp on every record; default now")]
        created_at: Option<String>,
        #[arg(long, help = "Write JSONL here instead of stdout")]
        out: Option<PathBuf>,
    },
    #[command(
        about = "Re-check that every evidence quote still sits where its record says",
        long_about = "Re-check that every evidence quote still sits where its record says.

Each evidence item is checked against the current file named by its source: intact, moved, changed, lost or missing. Items without a source are unanchored and do not fail the run. Exit codes: 0 all intact, 1 any moved, changed, lost or missing, 2 input error."
    )]
    Check {
        #[arg(help = "Evidence records, one JSON object or JSONL; - reads stdin")]
        records: String,
        #[arg(
            long,
            default_value = ".",
            help = "Directory relative source paths are read from"
        )]
        root: PathBuf,
        #[arg(long, help = "Print one JSON report instead of text")]
        json: bool,
    },
    #[command(
        about = "Write evidence records as an OTLP/JSON trace file (lumen-otel/0.1); sends nothing"
    )]
    Export {
        #[arg(help = "Evidence records, one JSON object or JSONL; - reads stdin")]
        records: String,
        #[arg(long, help = "OTLP/JSON file to write; - writes stdout")]
        otlp: String,
    },
    #[command(about = "Read an OTLP/JSON trace file written by export back into evidence records")]
    Import {
        #[arg(help = "OTLP/JSON trace file; - reads stdin")]
        file: String,
        #[arg(long, help = "Write JSONL here instead of stdout")]
        out: Option<PathBuf>,
    },
}

pub struct Refusal(String);

impl<E: std::fmt::Display> From<E> for Refusal {
    fn from(e: E) -> Self {
        Self(e.to_string())
    }
}

pub fn run(action: &EvidenceAction) -> u8 {
    let outcome = match action {
        EvidenceAction::Record {
            request,
            report,
            certificate,
            created_at,
            out,
        } => record(
            request,
            report,
            certificate.as_deref(),
            created_at.as_deref(),
            out.as_deref(),
        ),
        EvidenceAction::Check {
            records,
            root,
            json,
        } => check(records, root, *json),
        EvidenceAction::Export { records, otlp } => export(records, otlp),
        EvidenceAction::Import { file, out } => import(file, out.as_deref()),
    };
    match outcome {
        Ok(code) => code,
        Err(Refusal(message)) => {
            eprintln!("error: {message}");
            2
        }
    }
}

fn record(
    request: &str,
    report: &Path,
    certificate: Option<&Path>,
    created_at: Option<&str>,
    out: Option<&Path>,
) -> Result<u8, Refusal> {
    let requests: Vec<Request> = rows(&read(request)?)?;
    let reports: Vec<Report> = rows(&read(&report.display().to_string())?)?;
    if requests.len() != reports.len() {
        return Err(Refusal(format!(
            "{} requests but {} reports",
            requests.len(),
            reports.len()
        )));
    }
    let created_at = match created_at {
        Some(text) => iso_time(
            parse_time(text).ok_or_else(|| Refusal(format!("not an RFC 3339 time: {text}")))?,
        ),
        None => iso_time(lumen_core::now_ms()),
    };
    let expected = certificate
        .map(|path| CertificateFile::load(path).map(|file| file.certificate_sha256))
        .transpose()?;
    let records: Vec<Record> = requests
        .iter()
        .zip(&reports)
        .map(|(request, report)| Record::new(request, report, &created_at))
        .collect();
    if let Some(expected) = expected {
        for record in &records {
            let found = record.certificate.as_ref().map(|c| c.sha256.as_str());
            if found != Some(expected.as_str()) {
                return Err(Refusal(format!(
                    "record {} was not released under certificate {expected}",
                    record.id
                )));
            }
        }
    }
    write_lines(&records, out)?;
    Ok(0)
}

fn check(records: &str, root: &Path, json: bool) -> Result<u8, Refusal> {
    let records: Vec<Record> = rows(&read(records)?)?;
    let documents: HashMap<&str, Option<String>> = records
        .iter()
        .flat_map(recheck::paths)
        .map(|path| (path, document(root, path)))
        .collect();
    let findings: Vec<Finding> = records
        .iter()
        .flat_map(|record| recheck::check(record, |path| documents.get(path)?.as_deref()))
        .collect();
    let summary = recheck::summary(&findings);
    let mut stdout = std::io::stdout().lock();
    if json {
        let report = serde_json::json!({"summary": summary, "findings": findings});
        writeln!(stdout, "{}", serde_json::to_string_pretty(&report)?)?;
    } else {
        for f in findings
            .iter()
            .filter(|f| f.verdict != Staleness::Intact || f.context_changed)
        {
            writeln!(stdout, "{}", line(f))?;
        }
        let counts: Vec<String> = summary
            .verdicts
            .iter()
            .map(|(name, n)| format!("{n} {name}"))
            .collect();
        writeln!(
            stdout,
            "{} evidence items: {}",
            summary.evidence,
            counts.join(", ")
        )?;
    }
    Ok(u8::from(!summary.ok))
}

fn export(records: &str, otlp: &str) -> Result<u8, Refusal> {
    let records: Vec<Record> = rows(&read(records)?)?;
    let text = format!("{}\n", serde_json::to_string(&otel::export(&records))?);
    if otlp == "-" {
        std::io::stdout().lock().write_all(text.as_bytes())?;
    } else {
        std::fs::write(otlp, text).map_err(|e| Refusal(format!("cannot write {otlp}: {e}")))?;
    }
    Ok(0)
}

fn import(file: &str, out: Option<&Path>) -> Result<u8, Refusal> {
    let records = otel::import(&serde_json::from_str(&read(file)?)?)?;
    write_lines(&records, out)?;
    Ok(0)
}

fn document(root: &Path, source: &str) -> Option<String> {
    let path = Path::new(source);
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    let bytes = std::fs::read(path).ok()?;
    Some(normalize(&String::from_utf8_lossy(&bytes)))
}

fn line(f: &Finding) -> String {
    let moved = match (f.new_start, f.new_end) {
        (Some(s), Some(e)) => format!(" -> {s}-{e}"),
        _ => String::new(),
    };
    let flags: Vec<&str> = [
        ("repeated", f.repeated),
        ("context changed", f.context_changed),
    ]
    .into_iter()
    .filter_map(|(name, on)| on.then_some(name))
    .collect();
    let path = f.path.as_deref().unwrap_or("-");
    let mut text = format!(
        "{} claim {} {} {}: {} {}-{}{moved}",
        f.record,
        f.claim,
        f.source,
        path,
        f.verdict.name(),
        f.start,
        f.end
    );
    if !flags.is_empty() {
        text.push_str(&format!(" ({})", flags.join(", ")));
    }
    text
}

fn read(input: &str) -> Result<String, Refusal> {
    let mut text = String::new();
    let read = if input == "-" {
        std::io::stdin().read_to_string(&mut text).map(|_| ())
    } else {
        std::fs::read_to_string(input).map(|t| text = t)
    };
    read.map_err(|e| {
        Refusal(format!(
            "cannot read {input}: {e}; check the path, or pass - to read stdin, see {}#bad-input",
            lumen_core::TROUBLESHOOTING
        ))
    })?;
    Ok(text)
}

fn rows<T: DeserializeOwned>(text: &str) -> Result<Vec<T>, Refusal> {
    if let Ok(one) = serde_json::from_str::<T>(text) {
        return Ok(vec![one]);
    }
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| {
            serde_json::from_str(l).map_err(|e| {
                Refusal(format!(
                    "line {}: {e}; send one JSON object per line, see {}#bad-input",
                    i + 1,
                    lumen_core::TROUBLESHOOTING
                ))
            })
        })
        .collect()
}

fn write_lines<T: serde::Serialize>(items: &[T], out: Option<&Path>) -> Result<(), Refusal> {
    let mut text = String::new();
    for item in items {
        text.push_str(&serde_json::to_string(item)?);
        text.push('\n');
    }
    match out {
        Some(path) => std::fs::write(path, text)
            .map_err(|e| Refusal(format!("cannot write {}: {e}", path.display()))),
        None => Ok(std::io::stdout().lock().write_all(text.as_bytes())?),
    }
}
