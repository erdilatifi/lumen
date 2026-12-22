use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use lumen_certify::{
    Binding, CertificateFile, CertifyError, Enforcer, Monitor, OnAlarm, Watch, release_exact,
};
use lumen_core::config::CascadeConfig;
use lumen_core::traits::{Verifier, under};
use lumen_core::types::LlmPolicy;
use lumen_models::{Hardware, ModelsError};
use lumen_verify::typed::Glossary;
use lumen_verify::{
    Checker, Escalation, FORMAT, Lazy, Limits, Loaded, Outcome, Reason, Report, Request,
    VerdictName, VerifyError,
};
use serde_json::{Map, Value, json};

pub const INPUT_ERROR: u8 = 2;
pub const MODEL_MISSING: u8 = 3;
pub const DOES_NOT_FIT: u8 = 4;
pub const CERTIFICATE_REFUSED: u8 = 5;
pub const CHECKER_FAILED: u8 = 6;

const FIELDS: [&str; 8] = [
    "format",
    "id",
    "question",
    "answer",
    "passages",
    "answer_sentences",
    "citations",
    "options",
];
const RAGAS: [(&str, &str); 3] = [
    ("answer", "response"),
    ("passages", "retrieved_contexts"),
    ("question", "user_input"),
];
const DEEPEVAL: [(&str, &str); 3] = [
    ("answer", "actual_output"),
    ("passages", "retrieval_context"),
    ("question", "input"),
];

pub struct Args {
    pub input: Option<String>,
    pub answer: Option<String>,
    pub passages: Vec<String>,
    pub question: Option<String>,
    pub map: Vec<String>,
    pub out: Option<PathBuf>,
    pub json: bool,
    pub fail_on: Vec<String>,
    pub assurance: Option<String>,
    pub certificate: Option<PathBuf>,
    pub monitor: Option<PathBuf>,
    pub on_alarm: Option<OnAlarm>,
    pub stdio: bool,
    pub limits: Limits,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Metric {
    Count(VerdictName),
    Rate(VerdictName),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rule {
    metric: Metric,
    inclusive: bool,
    bound: f64,
}

struct Row {
    line: usize,
    bytes: usize,
    value: Value,
}

struct InputError {
    kind: &'static str,
    status: u16,
    detail: String,
}

impl InputError {
    fn invalid(detail: impl Into<String>) -> Self {
        Self {
            kind: "verify/invalid-request",
            status: 400,
            detail: detail.into(),
        }
    }

    fn at(line: usize, e: lumen_verify::VerifyError) -> Self {
        Self {
            kind: e.kind(),
            status: e.status(),
            detail: format!("line {line}: {e}"),
        }
    }

    fn within(self, input: &str) -> Self {
        let source = if input == "-" { "stdin" } else { input };
        Self {
            detail: format!(
                "{}; input {source}, see {}#bad-input",
                self.detail,
                lumen_core::TROUBLESHOOTING
            ),
            ..self
        }
    }

    fn problem(&self) -> Value {
        let title = match self.kind {
            "verify/too-large" => "Verify request too large",
            _ => "Invalid verify request",
        };
        json!({
            "type": format!("/problems/{}", self.kind),
            "title": title,
            "status": self.status,
            "detail": self.detail,
        })
    }
}

pub async fn run(
    args: Args,
    verifier_id: &str,
    models_dir: &Path,
    glossary: Arc<Glossary>,
    cascade: CascadeConfig,
    policy: LlmPolicy,
) -> Result<u8> {
    if args.stdio {
        return stdio(&args, verifier_id, models_dir, glossary, cascade, policy).await;
    }
    let human = args.answer.is_some() && !args.json;
    let (requests, rules) = match prepare(&args) {
        Ok(ready) => ready,
        Err(e) => {
            eprintln!("{}", e.problem());
            return Ok(INPUT_ERROR);
        }
    };
    let certificate = match args.certificate.as_deref().map(CertificateFile::load) {
        Some(Err(e)) => return Ok(certificate_refusal(&e)),
        Some(Ok(file)) => Some(file),
        None => None,
    };
    let watch = match (&certificate, args.monitor.as_deref()) {
        (Some(file), Some(path)) => match watch(path, file, args.on_alarm) {
            Ok(watch) => Some(watch),
            Err(e) => return Ok(certificate_refusal(&e)),
        },
        _ => None,
    };
    let escalation_model = cascade.model.clone();
    let checker = if certificate.is_none() && requests.iter().all(Request::is_exact) {
        None
    } else {
        match open(verifier_id, models_dir, policy).await {
            Ok((verifier, sha256)) => Some(Checker {
                glossary,
                escalation: Some(escalation(cascade, models_dir, policy)),
                ..Checker::new(verifier, sha256)
            }),
            Err(e) => {
                eprintln!("error: {e}");
                return Ok(refusal(&e).unwrap_or(MODEL_MISSING));
            }
        }
    };
    let enforcer = match (certificate, &checker) {
        (Some(file), Some(checker)) => {
            let escalation_sha256 = lumen_models::weights_sha256(&escalation_model, models_dir)
                .await
                .ok()
                .flatten();
            let running =
                Binding::of(&checker.info(file.binding.assurance.as_deref(), escalation_sha256));
            let enforcer = Enforcer::new(file, &running).and_then(|enforcer| {
                requests
                    .iter()
                    .try_for_each(|r| enforcer.check_assurance(r.options.assurance.as_deref()))
                    .map(|()| enforcer)
            });
            match enforcer {
                Ok(enforcer) => Some(enforcer),
                Err(e) => return Ok(certificate_refusal(&e)),
            }
        }
        _ => None,
    };
    let limits = args.limits;
    let checked = tokio::task::spawn_blocking(move || {
        check_all(checker.as_ref(), &requests, &limits).map(|checked| (checked, requests))
    })
    .await?;
    let (mut checked, requests) = match checked {
        Ok(checked) => checked,
        Err(e) => {
            if let Some(code) = e.downcast_ref::<VerifyError>().and_then(refusal) {
                return Ok(code);
            }
            return Err(e);
        }
    };
    if let Some(enforcer) = &enforcer {
        let now = lumen_core::now_ms();
        for (report, request) in checked.reports.iter_mut().zip(&requests) {
            match enforcer.apply(report, watch.as_ref(), now) {
                Ok(Some(OnAlarm::Exact)) => {
                    release_exact(report, &lumen_verify::check::check_exact(request, &limits)?);
                }
                Ok(_) => {}
                Err(e) => return Ok(certificate_refusal(&e)),
            }
        }
    }
    let mut sink: Box<dyn Write> = match &args.out {
        Some(path) => Box::new(std::io::BufWriter::new(std::fs::File::create(path)?)),
        None => Box::new(std::io::stdout().lock()),
    };
    for report in &checked.reports {
        if human && report.verifier.assurance.is_some() {
            released(report, &mut sink)?;
        } else if human {
            table(report, &mut sink)?;
        } else {
            writeln!(sink, "{}", serde_json::to_string(report)?)?;
        }
    }
    sink.flush()?;
    eprintln!("{}", checked.summary());
    let failed = rules.iter().any(|r| r.holds(&checked.reports));
    Ok(u8::from(failed))
}

async fn stdio(
    args: &Args,
    verifier_id: &str,
    models_dir: &Path,
    glossary: Arc<Glossary>,
    cascade: CascadeConfig,
    policy: LlmPolicy,
) -> Result<u8> {
    let mut sidecar = Sidecar {
        args,
        verifier_id,
        models_dir,
        glossary,
        cascade,
        policy,
        checker: None,
    };
    let mut stdout = std::io::stdout();
    let mut bytes = Vec::new();
    let mut number = 0;
    while {
        bytes.clear();
        std::io::stdin().lock().read_until(b'\n', &mut bytes)? > 0
    } {
        number += 1;
        let line = String::from_utf8_lossy(&bytes);
        if line.trim().is_empty() {
            continue;
        }
        let reply = match sidecar.answer(&line, number).await {
            Ok(report) => serde_json::to_value(report)?,
            Err((kind, message)) => json!({"error": {"kind": kind, "message": message}}),
        };
        writeln!(stdout, "{reply}")?;
        stdout.flush()?;
    }
    Ok(0)
}

struct Sidecar<'a> {
    args: &'a Args,
    verifier_id: &'a str,
    models_dir: &'a Path,
    glossary: Arc<Glossary>,
    cascade: CascadeConfig,
    policy: LlmPolicy,
    checker: Option<Arc<Checker>>,
}

impl Sidecar<'_> {
    async fn answer(
        &mut self,
        line: &str,
        number: usize,
    ) -> Result<Report, (&'static str, String)> {
        let value = serde_json::from_str(line).map_err(|e| {
            let docs = lumen_core::TROUBLESHOOTING;
            let detail =
                format!("line {number}: {e}; send one JSON object per line, see {docs}#bad-input");
            ("verify/invalid-request", detail)
        })?;
        let row = Row {
            line: number,
            bytes: line.trim_end().len(),
            value,
        };
        let limits = self.args.limits;
        let request = request(row, None, self.args.assurance.as_deref(), &limits)
            .map_err(|e| (e.kind, e.detail))?;
        if request.is_exact() {
            return lumen_verify::check::check_exact(&request, &limits)
                .map_err(|e| (e.kind(), e.to_string()));
        }
        let checker = self.checker().await?;
        tokio::task::spawn_blocking(move || checker.check(&request, &limits))
            .await
            .map_err(|e| ("verify/internal", e.to_string()))?
            .map(|outcome| outcome.report)
            .map_err(|e| (e.kind(), e.to_string()))
    }

    async fn checker(&mut self) -> Result<Arc<Checker>, (&'static str, String)> {
        if let Some(checker) = &self.checker {
            return Ok(checker.clone());
        }
        let (verifier, sha256) = open(self.verifier_id, self.models_dir, self.policy)
            .await
            .map_err(|e| (e.kind(), e.to_string()))?;
        let checker = Arc::new(Checker {
            glossary: self.glossary.clone(),
            escalation: Some(escalation(
                self.cascade.clone(),
                self.models_dir,
                self.policy,
            )),
            ..Checker::new(verifier, sha256)
        });
        self.checker = Some(checker.clone());
        Ok(checker)
    }
}

fn refusal(e: &VerifyError) -> Option<u8> {
    let code = match e {
        VerifyError::DoesNotFit(_) => DOES_NOT_FIT,
        VerifyError::Unavailable(_) => MODEL_MISSING,
        VerifyError::Failed(_) => CHECKER_FAILED,
        _ => return None,
    };
    let problem = json!({
        "type": format!("/problems/{}", e.kind()),
        "title": e.title(),
        "status": e.status(),
        "detail": e.to_string(),
    });
    eprintln!("{problem}");
    Some(code)
}

pub fn watch(
    path: &Path,
    certificate: &CertificateFile,
    on_alarm: Option<OnAlarm>,
) -> Result<Watch, CertifyError> {
    let watch = Watch::new(
        Monitor::load(path)?,
        certificate,
        on_alarm.unwrap_or_default(),
    )?;
    if on_alarm.is_none() {
        eprintln!(
            "notice: --on-alarm is not set; a monitor alarm withholds every release (abstain)"
        );
    }
    Ok(watch)
}

pub fn certificate_refusal(e: &CertifyError) -> u8 {
    let (title, status) = match e {
        CertifyError::Stale { .. } => ("Certificate does not cover this request", 409),
        _ => ("Certificate refused", 409),
    };
    let problem = json!({
        "type": format!("/problems/{}", e.kind()),
        "title": title,
        "status": status,
        "detail": e.to_string(),
    });
    eprintln!("{problem}");
    CERTIFICATE_REFUSED
}

pub(crate) fn policy(no_llm: bool) -> LlmPolicy {
    if no_llm {
        LlmPolicy::NoLlm
    } else {
        LlmPolicy::RemoteAllowed
    }
}

pub(crate) fn escalation(
    cascade: CascadeConfig,
    models_dir: &Path,
    policy: LlmPolicy,
) -> Escalation {
    let handle = tokio::runtime::Handle::current();
    let root = models_dir.to_path_buf();
    let id = cascade.model.clone();
    let load = move || {
        let started = Instant::now();
        let loaded = handle.block_on(load_escalation(&id, &root, policy))?;
        eprintln!(
            "verify: loaded {id} in {:.0} ms",
            started.elapsed().as_secs_f64() * 1000.0
        );
        Ok(loaded)
    };
    Escalation {
        verifier: Arc::new(Lazy::new(cascade.model, load)),
        low: cascade.low,
        high: cascade.high,
    }
}

async fn load_escalation(id: &str, root: &Path, policy: LlmPolicy) -> Result<Loaded, VerifyError> {
    lumen_models::admit_verifier(id, root, &Hardware::detect()).map_err(|e| match e {
        ModelsError::DoesNotFit { .. } => VerifyError::DoesNotFit(e.to_string()),
        ModelsError::Weights { .. } => {
            VerifyError::Unavailable(format!("{e}; run `lumen pull {id}`"))
        }
    })?;
    open_bound(id, root, policy).await
}

pub(crate) async fn open(
    id: &str,
    models_dir: &Path,
    policy: LlmPolicy,
) -> Result<(Arc<dyn Verifier>, Option<String>), VerifyError> {
    lumen_models::verifier_weights(id, models_dir)
        .map_err(|e| VerifyError::Unavailable(e.to_string()))?;
    open_bound(id, models_dir, policy).await
}

async fn open_bound(
    id: &str,
    models_dir: &Path,
    policy: LlmPolicy,
) -> Result<(Arc<dyn Verifier>, Option<String>), VerifyError> {
    let (verifier, sha256) = lumen_models::open_verifier(id, models_dir)
        .await
        .map_err(|e| {
            let hint = lumen_models::spec(id)
                .map(|_| format!("; run `lumen pull {id}`"))
                .unwrap_or_default();
            VerifyError::Unavailable(format!("verifier '{id}' cannot load ({e}){hint}"))
        })?;
    let verifier = under(verifier, policy)
        .map_err(|e| VerifyError::Failed(format!("verifier '{id}': {e}")))?;
    Ok((verifier, sha256))
}

fn prepare(args: &Args) -> Result<(Vec<Request>, Vec<Rule>), InputError> {
    let rules = args
        .fail_on
        .iter()
        .flat_map(|s| s.split(','))
        .filter(|s| !s.trim().is_empty())
        .map(Rule::parse)
        .collect::<Result<Vec<_>, _>>()?;
    let map = mapping(&args.map)?;
    let rows = match (&args.input, &args.answer) {
        (Some(_), Some(_)) => {
            return Err(InputError::invalid(
                "INPUT and --answer cannot be used together",
            ));
        }
        (None, None) => {
            return Err(InputError::invalid(
                "give an INPUT path, - for stdin, or --answer with --passage",
            ));
        }
        (None, Some(answer)) => vec![single(args, answer)],
        (Some(input), None) => rows(&read(input)?).map_err(|e| e.within(input))?,
    };
    let source = args.input.as_deref().unwrap_or("--answer");
    let requests = rows
        .into_iter()
        .map(|row| request(row, map.as_ref(), args.assurance.as_deref(), &args.limits))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.within(source))?;
    Ok((requests, rules))
}

fn single(args: &Args, answer: &str) -> Row {
    let mut value = json!({"format": FORMAT, "answer": answer, "passages": args.passages});
    if let Some(question) = &args.question {
        value["question"] = json!(question);
    }
    Row {
        line: 1,
        bytes: value.to_string().len(),
        value,
    }
}

fn read(input: &str) -> Result<String, InputError> {
    let mut text = String::new();
    let read = if input == "-" {
        std::io::stdin().read_to_string(&mut text).map(|_| ())
    } else {
        std::fs::read_to_string(input).map(|t| text = t)
    };
    read.map_err(|e| {
        InputError::invalid(format!(
            "cannot read {input}: {e}; check the path, or pass - to read stdin, see {}#bad-input",
            lumen_core::TROUBLESHOOTING
        ))
    })?;
    Ok(text)
}

fn rows(text: &str) -> Result<Vec<Row>, InputError> {
    if text.trim_start().starts_with('{')
        && let Ok(value) = serde_json::from_str::<Value>(text)
    {
        return Ok(vec![Row {
            line: 1,
            bytes: text.len(),
            value,
        }]);
    }
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| {
            serde_json::from_str(l)
                .map(|value| Row {
                    line: i + 1,
                    bytes: l.len(),
                    value,
                })
                .map_err(|e| InputError::invalid(format!("line {}: {e}", i + 1)))
        })
        .collect()
}

fn mapping(pairs: &[String]) -> Result<Option<Vec<(String, String)>>, InputError> {
    let entries: Vec<&str> = pairs
        .iter()
        .flat_map(|s| s.split(','))
        .filter(|s| !s.trim().is_empty())
        .collect();
    if entries.is_empty() {
        return Ok(None);
    }
    entries
        .into_iter()
        .map(|entry| {
            let (field, key) = entry.split_once('=').ok_or_else(|| {
                InputError::invalid(format!("--map entry '{entry}' is not FIELD=KEY"))
            })?;
            let field = field.trim();
            if !FIELDS.contains(&field) {
                return Err(InputError::invalid(format!(
                    "--map field '{field}' is not a request field; use one of {}",
                    FIELDS.join(", ")
                )));
            }
            Ok((field.to_string(), key.trim().to_string()))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

fn request(
    row: Row,
    map: Option<&Vec<(String, String)>>,
    assurance: Option<&str>,
    limits: &Limits,
) -> Result<Request, InputError> {
    let line = row.line;
    if row.bytes > limits.max_bytes {
        return Err(InputError::at(
            line,
            lumen_verify::VerifyError::TooLarge(format!(
                "request is {} bytes; the limit is {}",
                row.bytes, limits.max_bytes
            )),
        ));
    }
    let Value::Object(object) = row.value else {
        return Err(InputError::invalid(format!(
            "line {line}: a request must be a JSON object"
        )));
    };
    let value = match map {
        Some(map) => remap(&object, map.iter().map(|(f, k)| (f.as_str(), k.as_str()))),
        None if object.contains_key("format") => Value::Object(object),
        None => sniff(&object).ok_or_else(|| {
            InputError::invalid(format!(
                "line {line}: no \"format\" field and the row is neither a Ragas row (response, retrieved_contexts) nor a DeepEval row (actual_output, retrieval_context); pass --map"
            ))
        })?,
    };
    let mut request: Request = serde_json::from_value(value)
        .map_err(|e| InputError::invalid(format!("line {line}: {e}")))?;
    if let Some(assurance) = assurance {
        request.options.assurance = Some(assurance.to_string());
    }
    lumen_verify::request::prepare(&request, limits).map_err(|e| InputError::at(line, e))?;
    Ok(request)
}

fn sniff(object: &Map<String, Value>) -> Option<Value> {
    let matches =
        |shape: &[(&str, &str); 3]| shape[..2].iter().all(|(_, k)| object.contains_key(*k));
    match (matches(&RAGAS), matches(&DEEPEVAL)) {
        (true, false) => Some(remap(object, RAGAS.into_iter())),
        (false, true) => Some(remap(object, DEEPEVAL.into_iter())),
        _ => None,
    }
}

fn remap<'a>(object: &Map<String, Value>, map: impl Iterator<Item = (&'a str, &'a str)>) -> Value {
    let mut out: Map<String, Value> = object
        .iter()
        .filter(|(k, _)| FIELDS.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (field, key) in map {
        match object.get(key) {
            Some(v) if !v.is_null() => {
                out.insert(field.to_string(), v.clone());
            }
            _ => {
                out.remove(field);
            }
        }
    }
    out.insert("format".into(), json!(FORMAT));
    Value::Object(out)
}

struct Checked {
    reports: Vec<Report>,
    millis: Vec<f64>,
    seconds: f64,
    quoted: usize,
}

fn check_all(checker: Option<&Checker>, requests: &[Request], limits: &Limits) -> Result<Checked> {
    let started = Instant::now();
    let mut checked = Checked {
        reports: Vec::with_capacity(requests.len()),
        millis: Vec::with_capacity(requests.len()),
        seconds: 0.0,
        quoted: 0,
    };
    for request in requests {
        let t = Instant::now();
        let outcome = match checker {
            Some(checker) => checker.check(request, limits)?,
            None => Outcome {
                report: lumen_verify::check::check_exact(request, limits)?,
                quoted: 0,
                escalated: Vec::new(),
            },
        };
        checked.millis.push(t.elapsed().as_secs_f64() * 1000.0);
        checked.quoted += outcome.quoted;
        checked.reports.push(outcome.report);
    }
    checked.seconds = started.elapsed().as_secs_f64();
    Ok(checked)
}

impl Checked {
    fn summary(&self) -> String {
        let sentences: usize = self.reports.iter().map(|r| r.sentences.len()).sum();
        let mut millis = self.millis.clone();
        millis.sort_by(f64::total_cmp);
        let rate = if self.seconds > 0.0 {
            sentences as f64 / self.seconds
        } else {
            0.0
        };
        let all = || self.reports.iter().flat_map(|r| &r.sentences);
        let mix: Vec<String> = VerdictName::ALL
            .into_iter()
            .map(|v| {
                format!(
                    "{} {}",
                    v.as_str(),
                    all().filter(|s| s.verdict == v).count()
                )
            })
            .collect();
        let skipped = all().filter(|s| !checkable(&s.reasons)).count();
        format!(
            "verify: {} requests, {sentences} sentences, {:.3} s, {rate:.1} sentences/s, p50 {:.1} ms, p95 {:.1} ms; {} (quoted {}, not checkable {skipped})",
            self.reports.len(),
            self.seconds,
            percentile(&millis, 0.50),
            percentile(&millis, 0.95),
            mix.join(", "),
            self.quoted,
        )
    }
}

fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn table(report: &Report, sink: &mut dyn Write) -> std::io::Result<()> {
    for s in &report.sentences {
        let reasons: Vec<String> = s
            .reasons
            .iter()
            .filter_map(|r| serde_json::to_value(r).ok())
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
        writeln!(
            sink,
            "{:>3}  {:<12} {:.2}  {}  {}",
            s.index,
            s.verdict.as_str(),
            s.score,
            s.text.trim(),
            if reasons.is_empty() {
                String::new()
            } else {
                format!("[{}]", reasons.join(", "))
            }
        )?;
    }
    writeln!(sink, "status: {}", report.status.as_str())
}

fn released(report: &Report, sink: &mut dyn Write) -> std::io::Result<()> {
    for s in &report.sentences {
        let text = s.text.trim();
        if s.verdict == VerdictName::Supported {
            writeln!(sink, "{text}")?;
        } else {
            writeln!(sink, "[unverified] {text}")?;
        }
    }
    writeln!(sink, "status: {}", report.status.as_str())
}

fn checkable(reasons: &[Reason]) -> bool {
    !reasons
        .iter()
        .any(|r| matches!(r, Reason::NotCheckable | Reason::UnsupportedLanguage))
}

impl Rule {
    fn parse(text: &str) -> Result<Self, InputError> {
        let bad = || {
            InputError::invalid(format!(
                "--fail-on '{}' is not METRIC > N or METRIC >= N with METRIC a verdict or <verdict>_rate",
                text.trim()
            ))
        };
        let (name, inclusive, bound) = if let Some((l, r)) = text.split_once(">=") {
            (l, true, r)
        } else if let Some((l, r)) = text.split_once('>') {
            (l, false, r)
        } else {
            return Err(bad());
        };
        let name = name.trim();
        let verdict = |n: &str| VerdictName::ALL.into_iter().find(|v| v.as_str() == n);
        let metric = match name.strip_suffix("_rate") {
            Some(base) => Metric::Rate(verdict(base).ok_or_else(bad)?),
            None => Metric::Count(verdict(name).ok_or_else(bad)?),
        };
        let bound = bound.trim().parse::<f64>().map_err(|_| bad())?;
        Ok(Self {
            metric,
            inclusive,
            bound,
        })
    }

    fn value(&self, reports: &[Report]) -> f64 {
        let sentences = reports.iter().flat_map(|r| &r.sentences);
        match self.metric {
            Metric::Count(v) => sentences.filter(|s| s.verdict == v).count() as f64,
            Metric::Rate(v) => {
                let checkable: Vec<_> = sentences.filter(|s| checkable(&s.reasons)).collect();
                if checkable.is_empty() {
                    0.0
                } else {
                    checkable.iter().filter(|s| s.verdict == v).count() as f64
                        / checkable.len() as f64
                }
            }
        }
    }

    fn holds(&self, reports: &[Report]) -> bool {
        let value = self.value(reports);
        if self.inclusive {
            value >= self.bound
        } else {
            value > self.bound
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fail_on_expressions_parse() {
        assert_eq!(
            Rule::parse("contradicted > 0").ok(),
            Some(Rule {
                metric: Metric::Count(VerdictName::Contradicted),
                inclusive: false,
                bound: 0.0
            })
        );
        assert_eq!(
            Rule::parse("unsupported_rate>=0.25").ok(),
            Some(Rule {
                metric: Metric::Rate(VerdictName::Unsupported),
                inclusive: true,
                bound: 0.25
            })
        );
        for bad in ["wrong > 1", "supported < 1", "supported > x", "supported"] {
            assert!(Rule::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rows_are_json_or_jsonl() {
        assert_eq!(rows("{\"a\": 1}").ok().map(|r| r.len()), Some(1));
        let jsonl = rows("{\"a\": 1}\n\n{\"a\": 2}\n").ok().unwrap();
        assert_eq!(jsonl.iter().map(|r| r.line).collect::<Vec<_>>(), [1, 3]);
        assert!(rows("{\"a\": 1}\nnot json").is_err());
    }

    #[test]
    fn ragas_and_deepeval_rows_are_sniffed() {
        let limits = Limits::default();
        let row = |value: Value| Row {
            line: 1,
            bytes: 10,
            value,
        };
        let ragas = request(
            row(json!({"user_input": "q?", "response": "The pool has 4 workers.", "retrieved_contexts": ["The pool has 4 workers."], "reference": "x"})),
            None,
            None,
            &limits,
        )
        .ok()
        .unwrap();
        assert_eq!(ragas.question.as_deref(), Some("q?"));
        assert_eq!(ragas.answer, "The pool has 4 workers.");
        let deepeval = request(
            row(json!({"input": "q?", "actual_output": "A b.", "retrieval_context": ["A b."]})),
            None,
            None,
            &limits,
        )
        .ok()
        .unwrap();
        assert_eq!(deepeval.answer, "A b.");
        let both = json!({"response": "A.", "retrieved_contexts": ["A."], "actual_output": "A.", "retrieval_context": ["A."]});
        assert!(request(row(both), None, None, &limits).is_err());
        assert!(request(row(json!({"text": "A."})), None, None, &limits).is_err());
        let map = mapping(&["answer=out,passages=ctx".into()]).ok().unwrap();
        let mapped = request(
            row(json!({"out": "A b.", "ctx": ["A b."], "id": "r1"})),
            map.as_ref(),
            None,
            &limits,
        )
        .ok()
        .unwrap();
        assert_eq!(mapped.id.as_deref(), Some("r1"));
        assert!(mapping(&["nope=x".into()]).is_err());
    }
}
