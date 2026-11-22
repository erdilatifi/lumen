use std::sync::Arc;

use lumen_core::text::CharMap;
use lumen_core::traits::Verifier;

use crate::format::{Report, Request, SentenceReport, Summary, VerdictName, VerifierInfo};
use crate::request::{Limits, VerifyError, prepare};
use crate::{DISTRIBUTION, FORMAT};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pairs {
    pub batched: usize,
    pub live: usize,
    pub unused: usize,
}

pub struct Outcome {
    pub report: Report,
    pub pairs: Pairs,
}

pub struct Checker {
    pub verifier: Arc<dyn Verifier>,
    pub backend_sha256: Option<String>,
    pub margin: f32,
}

impl Checker {
    pub fn new(verifier: Arc<dyn Verifier>, backend_sha256: Option<String>) -> Self {
        Self {
            verifier,
            backend_sha256,
            margin: 0.0,
        }
    }

    pub fn check(&self, request: &Request, limits: &Limits) -> Result<Outcome, VerifyError> {
        let prepared = prepare(request, limits)?;
        let map = CharMap::new(&request.answer);
        let mut summary = Summary::default();
        let sentences: Vec<SentenceReport> = prepared
            .sentences
            .iter()
            .enumerate()
            .map(|(index, &(s, e))| {
                summary.add(VerdictName::Unsupported);
                SentenceReport {
                    index,
                    start: map.to_char(s),
                    end: map.to_char(e),
                    text: request.answer[s..e].to_string(),
                    verdict: VerdictName::Unsupported,
                    score: 0.0,
                    probability: None,
                    reasons: Vec::new(),
                    evidence: Vec::new(),
                }
            })
            .collect();
        Ok(Outcome {
            report: Report {
                format: FORMAT.to_string(),
                id: request.id.clone(),
                verifier: VerifierInfo {
                    name: DISTRIBUTION.to_string(),
                    version: env!("CARGO_PKG_VERSION").to_string(),
                    backend: self.verifier.id().to_string(),
                    backend_sha256: self.backend_sha256.clone(),
                    calibration: None,
                    mode: "default".to_string(),
                    uncertain_margin: 0.0,
                },
                status: VerdictName::Unsupported,
                sentences,
                summary,
                verified_text: String::new(),
            },
            pairs: Pairs::default(),
        })
    }
}
