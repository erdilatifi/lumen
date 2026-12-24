use std::path::PathBuf;

use thiserror::Error;

use crate::judgement::Purpose;

#[derive(Debug, Error)]
pub enum CertifyError {
    #[error("{have} candidate answers, the plan needs {need}")]
    TooFewCandidates { have: usize, need: usize },
    #[error("{path}:{line}: {message}")]
    Parse {
        path: PathBuf,
        line: usize,
        message: String,
    },
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("report {id} has a different verifier binding: {fields}")]
    BindingMismatch { id: String, fields: String },
    #[error("no report for sampled request {0}")]
    MissingReport(String),
    #[error("the planted sentence of control {0} changed when it was verified")]
    PlantedMoved(String),
    #[error("the run has not been built; run `lumen certify build` first")]
    NotBuilt,
    #[error("no reports to build from")]
    NoReports,
    #[error("reviewer name {0:?} must match [a-z0-9-]{{1,32}}")]
    ReviewerName(String),
    #[error("expected format {expected}, found {found}")]
    Format {
        expected: &'static str,
        found: String,
    },
    #[error("unknown item {0}")]
    UnknownItem(String),
    #[error("item {item} has {sentences} sentences, sentence {index} is out of range")]
    SentenceOutOfRange {
        item: String,
        index: usize,
        sentences: usize,
    },
    #[error("issuing needs exactly two reviewers, found {0}")]
    ReviewerCount(usize),
    #[error("{reviewer} has {left} items left")]
    Unfinished { reviewer: String, left: usize },
    #[error("control tier {tier} has {have} controls, needs {more} more")]
    TooFewControls { tier: String, have: u64, more: u64 },
    #[error(transparent)]
    Stats(#[from] lumen_stats::StatsError),
    #[error("certificate refused: bound {certificate}, running {running}; fields differ: {fields}")]
    Refused {
        certificate: String,
        running: String,
        fields: String,
    },
    #[error("{0}")]
    NotCertifiable(String),
    #[error("the certificate is bound to assurance {bound}, the request asks for {requested}")]
    Stale { bound: String, requested: String },
    #[error("certificate refused: {0}")]
    Certificate(String),
    #[error("monitor refused: {0}")]
    Monitor(String),
    #[error("the monitor is bound to certificate {monitor}, the server runs {certificate}")]
    MonitorMismatch {
        monitor: String,
        certificate: String,
    },
    #[error(
        "judgement of claim {claim} was already used for {first} by {holder}; it cannot be used for {purpose}"
    )]
    JudgementSpent {
        claim: String,
        purpose: Purpose,
        first: Purpose,
        holder: String,
    },
    #[error("the certificate was withdrawn on {at}: {reasons}")]
    Withdrawn { at: String, reasons: String },
    #[error("corpus certificate: {0}")]
    Corpus(String),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl CertifyError {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Stale { .. } => "verify/certificate-stale",
            Self::Refused { .. }
            | Self::Certificate(_)
            | Self::NotCertifiable(_)
            | Self::Withdrawn { .. }
            | Self::MonitorMismatch { .. } => "verify/certificate-refused",
            _ => "certify/invalid",
        }
    }

    pub fn io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io { path, source }
    }
}
