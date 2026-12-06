use lumen_core::span::Anchor;
use serde::{Deserialize, Serialize};

use crate::format::{
    CertificateInfo, EvidenceReport, MonitorInfo, Passage, Reason, Report, Request, SentenceReport,
    VerdictName, VerifierInfo,
};
use crate::request::resolved;

pub const EVIDENCE_FORMAT: &str = "lumen-evidence/0.1";
pub const CERTIFICATE_FORMAT: &str = "lumen-certificate/1";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub format: String,
    pub id: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    pub answer: String,
    pub status: VerdictName,
    pub verified_text: String,
    pub verifier: VerifierInfo,
    pub sources: Vec<SourceRef>,
    pub claims: Vec<Claim>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate: Option<CertificateRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRef {
    pub id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub index: usize,
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub verdict: VerdictName,
    pub score: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probability: Option<f64>,
    pub reasons: Vec<Reason>,
    pub evidence: Vec<Evidence>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub source: String,
    pub score: f64,
    pub selector: (TextQuoteSelector, TextPositionSelector),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "QuoteWire", into = "QuoteWire")]
pub struct TextQuoteSelector {
    pub exact: String,
    pub prefix: String,
    pub suffix: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "PositionWire", into = "PositionWire")]
pub struct TextPositionSelector {
    pub start: usize,
    pub end: usize,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum QuoteWire {
    TextQuoteSelector {
        exact: String,
        prefix: String,
        suffix: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum PositionWire {
    TextPositionSelector { start: usize, end: usize },
}

impl From<QuoteWire> for TextQuoteSelector {
    fn from(wire: QuoteWire) -> Self {
        let QuoteWire::TextQuoteSelector {
            exact,
            prefix,
            suffix,
        } = wire;
        Self {
            exact,
            prefix,
            suffix,
        }
    }
}

impl From<TextQuoteSelector> for QuoteWire {
    fn from(quote: TextQuoteSelector) -> Self {
        Self::TextQuoteSelector {
            exact: quote.exact,
            prefix: quote.prefix,
            suffix: quote.suffix,
        }
    }
}

impl From<PositionWire> for TextPositionSelector {
    fn from(wire: PositionWire) -> Self {
        let PositionWire::TextPositionSelector { start, end } = wire;
        Self { start, end }
    }
}

impl From<TextPositionSelector> for PositionWire {
    fn from(position: TextPositionSelector) -> Self {
        Self::TextPositionSelector {
            start: position.start,
            end: position.end,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CertificateRecord {
    pub format: String,
    pub sha256: String,
    pub preset: String,
    pub alpha: f64,
    pub delta: f64,
    pub threshold: f64,
    pub released: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<MonitorInfo>,
}

impl From<&CertificateInfo> for CertificateRecord {
    fn from(info: &CertificateInfo) -> Self {
        Self {
            format: CERTIFICATE_FORMAT.into(),
            sha256: info.sha256.clone(),
            preset: info.preset.clone(),
            alpha: info.alpha,
            delta: info.delta,
            threshold: info.threshold,
            released: info.released,
            monitor: info.monitor.clone(),
        }
    }
}

impl Evidence {
    pub fn quote(&self) -> &TextQuoteSelector {
        &self.selector.0
    }

    pub fn position(&self) -> TextPositionSelector {
        self.selector.1
    }
}

impl Record {
    pub fn new(request: &Request, report: &Report, created_at: &str) -> Self {
        let passages = resolved(request);
        let id = report
            .id
            .clone()
            .or_else(|| request.id.clone())
            .unwrap_or_else(|| {
                let digest = lumen_core::content_hash(&format!("{created_at}\n{}", request.answer));
                format!("ev-{}", &digest[..16])
            });
        Self {
            format: EVIDENCE_FORMAT.into(),
            id,
            created_at: created_at.into(),
            question: request.question.clone(),
            answer: request.answer.clone(),
            status: report.status,
            verified_text: report.verified_text.clone(),
            verifier: report.verifier.clone(),
            sources: passages.iter().map(source_ref).collect(),
            claims: report
                .sentences
                .iter()
                .map(|s| claim(s, &passages))
                .collect(),
            certificate: report.certificate.as_ref().map(CertificateRecord::from),
        }
    }

    pub fn source(&self, id: &str) -> Option<&SourceRef> {
        self.sources.iter().find(|s| s.id == id)
    }
}

fn source_ref(passage: &Passage) -> SourceRef {
    SourceRef {
        id: passage.id.clone(),
        text: passage.text.clone(),
        source: passage.source.clone(),
        revision: passage.revision.clone(),
        offset: passage.offset,
    }
}

fn claim(sentence: &SentenceReport, passages: &[Passage]) -> Claim {
    Claim {
        index: sentence.index,
        start: sentence.start,
        end: sentence.end,
        text: sentence.text.clone(),
        verdict: sentence.verdict,
        score: sentence.score,
        probability: sentence.probability,
        reasons: sentence.reasons.clone(),
        evidence: sentence
            .evidence
            .iter()
            .map(|e| evidence(e, passages))
            .collect(),
    }
}

fn evidence(report: &EvidenceReport, passages: &[Passage]) -> Evidence {
    let passage = passages.iter().find(|p| p.id == report.passage);
    let (exact, prefix, suffix) = match passage {
        Some(p) => {
            let anchor = Anchor::capture(&p.text, report.start, report.end);
            (anchor.text, anchor.prefix, anchor.suffix)
        }
        None => (report.quote.clone(), String::new(), String::new()),
    };
    let base = passage.and_then(|p| p.offset).unwrap_or(0);
    Evidence {
        source: report.passage.clone(),
        score: report.score,
        selector: (
            TextQuoteSelector {
                exact,
                prefix,
                suffix,
            },
            TextPositionSelector {
                start: base + report.start,
                end: base + report.end,
            },
        ),
    }
}
