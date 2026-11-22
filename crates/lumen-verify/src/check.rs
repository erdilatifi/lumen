use std::collections::HashMap;
use std::sync::Arc;

use lumen_core::events::{ClaimCheck, ClaimStatus, Contradiction, EvidenceSpan};
use lumen_core::pack::Source;
use lumen_core::text::{CharMap, char_slice, content_words, token_count};
use lumen_core::traits::Verifier;
use lumen_core::types::Chunk;

use crate::batch::{Prefetched, Recorder};
use crate::claims::{
    Evidence, assess_cited, contradiction_cited, guard, is_number_token, strip_citations,
    thresholds,
};
use crate::format::{
    EvidenceReport, Passage, Reason, Report, Request, SentenceReport, Summary, VerdictName,
    VerifierInfo,
};
use crate::request::{Limits, VerifyError, prepare};
use crate::{DISTRIBUTION, FORMAT, language, margin};

pub const SOCIAL: [&str; 8] = [
    "thanks",
    "thank you",
    "you're welcome",
    "sure",
    "hope this helps",
    "glad to help",
    "happy to help",
    "good luck",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pairs {
    pub batched: usize,
    pub live: usize,
    pub unused: usize,
}

pub struct Outcome {
    pub report: Report,
    pub pairs: Pairs,
    pub quoted: usize,
}

pub struct Checker {
    pub verifier: Arc<dyn Verifier>,
    pub backend_sha256: Option<String>,
    pub margin: f32,
    pub batched: bool,
}

struct Sentence {
    index: usize,
    bytes: (usize, usize),
    claim: String,
    cited: Vec<String>,
    skipped: Option<Reason>,
}

struct Corpus {
    sources: Vec<Source>,
    chunks: HashMap<String, Chunk>,
}

impl Checker {
    pub fn new(verifier: Arc<dyn Verifier>, backend_sha256: Option<String>) -> Self {
        let margin = margin::for_backend(verifier.id());
        Self {
            verifier,
            backend_sha256,
            margin,
            batched: true,
        }
    }

    pub fn check(&self, request: &Request, limits: &Limits) -> Result<Outcome, VerifyError> {
        let prepared = prepare(request, limits)?;
        let corpus = corpus(&prepared.passages);
        let every: Vec<String> = prepared.passages.iter().map(|p| p.id.clone()).collect();
        let english = language::is_english(&request.answer, request.options.language.as_deref());
        let sentences: Vec<Sentence> = prepared
            .sentences
            .iter()
            .zip(&prepared.cited)
            .enumerate()
            .map(|(index, (&bytes, cited))| {
                let claim = strip_citations(&request.answer[bytes.0..bytes.1]);
                let skipped = if !english {
                    Some(Reason::UnsupportedLanguage)
                } else if !checkable(&claim) {
                    Some(Reason::NotCheckable)
                } else {
                    None
                };
                Sentence {
                    index,
                    bytes,
                    claim,
                    cited: cited.clone().unwrap_or_else(|| every.clone()),
                    skipped,
                }
            })
            .collect();
        let question = request.question.as_deref().unwrap_or("");
        let (checks, pairs) = if self.batched {
            let recorder = Recorder::new(self.verifier.id());
            judge_all(&recorder, &sentences, &corpus, question);
            let prefetched = Prefetched::new(self.verifier.clone(), recorder.into_pairs());
            let checks = judge_all(&prefetched, &sentences, &corpus, question);
            (checks, prefetched.pairs())
        } else {
            let checks = judge_all(self.verifier.as_ref(), &sentences, &corpus, question);
            (checks, Pairs::default())
        };
        let quoted = checks
            .iter()
            .flatten()
            .filter(|c| c.status == Some(ClaimStatus::Quoted))
            .count();
        let t = thresholds(self.verifier.id());
        let map = CharMap::new(&request.answer);
        let mut summary = Summary::default();
        let reports: Vec<SentenceReport> = sentences
            .iter()
            .zip(checks)
            .map(|(sentence, check)| {
                let (verdict, score, reasons, evidence) = match check {
                    None => (
                        VerdictName::Uncertain,
                        0.0,
                        sentence.skipped.into_iter().collect(),
                        Vec::new(),
                    ),
                    Some(check) => {
                        let (verdict, low) = verdict(&check, t.supported + self.margin);
                        let reasons = reasons(&check, verdict, low, t.partial);
                        let evidence = check
                            .evidence
                            .iter()
                            .map(|e| evidence_report(e, &prepared.passages))
                            .collect();
                        (verdict, round(check.score), reasons, evidence)
                    }
                };
                summary.add(verdict);
                SentenceReport {
                    index: sentence.index,
                    start: map.to_char(sentence.bytes.0),
                    end: map.to_char(sentence.bytes.1),
                    text: request.answer[sentence.bytes.0..sentence.bytes.1].to_string(),
                    verdict,
                    score,
                    probability: None,
                    reasons,
                    evidence,
                }
            })
            .collect();
        let verified_text = reports
            .iter()
            .filter(|s| s.verdict == VerdictName::Supported)
            .map(|s| s.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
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
                    uncertain_margin: round(self.margin),
                },
                status: status(&reports),
                sentences: reports,
                summary,
                verified_text,
            },
            pairs,
            quoted,
        })
    }
}

fn judge_all(
    verifier: &dyn Verifier,
    sentences: &[Sentence],
    corpus: &Corpus,
    question: &str,
) -> Vec<Option<ClaimCheck>> {
    sentences
        .iter()
        .map(|s| {
            s.skipped
                .is_none()
                .then(|| judge(verifier, s, corpus, question))
        })
        .collect()
}

fn judge(
    verifier: &dyn Verifier,
    sentence: &Sentence,
    corpus: &Corpus,
    question: &str,
) -> ClaimCheck {
    contradiction_cited(
        sentence.index,
        &sentence.claim,
        sentence.bytes,
        &corpus.sources,
        &corpus.chunks,
        sentence.cited.clone(),
    )
    .unwrap_or_else(|| {
        guard(assess_cited(
            verifier,
            sentence.index,
            &sentence.claim,
            sentence.bytes,
            Evidence {
                question,
                sources: &corpus.sources,
                chunks: &corpus.chunks,
            },
            sentence.cited.clone(),
        ))
    })
}

fn corpus(passages: &[Passage]) -> Corpus {
    let mut sources = Vec::with_capacity(passages.len());
    let mut chunks = HashMap::with_capacity(passages.len());
    for (ordinal, passage) in passages.iter().enumerate() {
        let end = passage.text.chars().count();
        let tokens = token_count(&passage.text);
        sources.push(Source {
            tag: passage.id.clone(),
            document_id: passage.id.clone(),
            revision: 1,
            chunk_ids: vec![passage.id.clone()],
            start: 0,
            end,
            text: passage.text.clone(),
            tokens,
            score: 1.0,
        });
        chunks.insert(
            passage.id.clone(),
            Chunk {
                id: passage.id.clone(),
                index_id: "verify".into(),
                document_id: passage.id.clone(),
                revision: 1,
                ordinal: ordinal as i64,
                start: 0,
                end,
                heading_path: vec![],
                text: passage.text.clone(),
                tokens,
            },
        );
    }
    Corpus { sources, chunks }
}

fn checkable(claim: &str) -> bool {
    let words: Vec<String> = claim
        .replace('\u{2019}', "'")
        .to_lowercase()
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
                .to_string()
        })
        .filter(|w| !w.is_empty())
        .collect();
    if SOCIAL.contains(&words.join(" ").as_str()) {
        return false;
    }
    !content_words(claim).is_empty() || words.iter().any(|w| is_number_token(w))
}

fn verdict(check: &ClaimCheck, supported_at: f32) -> (VerdictName, bool) {
    match check.status {
        Some(ClaimStatus::Quoted) => (VerdictName::Supported, false),
        Some(ClaimStatus::Entailed) if check.score >= supported_at => {
            (VerdictName::Supported, false)
        }
        Some(ClaimStatus::Entailed) => (VerdictName::Uncertain, true),
        Some(ClaimStatus::Partial) => (VerdictName::Partial, false),
        Some(ClaimStatus::Contradicted) => (VerdictName::Contradicted, false),
        Some(ClaimStatus::Unsupported | ClaimStatus::Stale) | None => {
            (VerdictName::Unsupported, false)
        }
    }
}

fn reasons(check: &ClaimCheck, verdict: VerdictName, low: bool, partial_at: f32) -> Vec<Reason> {
    let mut out = Vec::new();
    if low {
        out.push(Reason::LowMargin);
    }
    if check.clause_decided {
        out.push(Reason::WeakestClause);
    }
    match verdict {
        VerdictName::Unsupported if check.evidence.iter().all(|e| e.score < partial_at) => {
            out.push(Reason::NoEntailingPassage);
        }
        VerdictName::Partial => out.extend(check.unmatched.iter().map(|token| {
            if is_number_token(token) {
                Reason::NumberMismatch
            } else {
                Reason::EntityMismatch
            }
        })),
        VerdictName::Contradicted if check.contradictions.is_empty() => {
            out.push(Reason::EntityMismatch);
        }
        VerdictName::Contradicted => out.extend(check.contradictions.iter().map(|c| match c {
            Contradiction::Number => Reason::NumberMismatch,
            Contradiction::Entity => Reason::EntityMismatch,
            Contradiction::Negation => Reason::NegationMismatch,
        })),
        _ => {}
    }
    out.sort();
    out.dedup();
    out
}

fn evidence_report(span: &EvidenceSpan, passages: &[Passage]) -> EvidenceReport {
    let passage = passages.iter().find(|p| p.id == span.source_tag);
    let offset = passage.and_then(|p| p.offset);
    EvidenceReport {
        passage: span.source_tag.clone(),
        start: span.start,
        end: span.end,
        quote: passage.map_or_else(
            || span.text.clone(),
            |p| char_slice(&p.text, span.start, span.end).to_string(),
        ),
        score: round(span.score),
        source: passage.and_then(|p| p.source.clone()),
        revision: passage.and_then(|p| p.revision.clone()),
        source_start: offset.map(|o| o + span.start),
        source_end: offset.map(|o| o + span.end),
    }
}

pub fn status(sentences: &[SentenceReport]) -> VerdictName {
    let checkable: Vec<VerdictName> = sentences
        .iter()
        .filter(|s| {
            !s.reasons
                .iter()
                .any(|r| matches!(r, Reason::NotCheckable | Reason::UnsupportedLanguage))
        })
        .map(|s| s.verdict)
        .collect();
    let any = |v: VerdictName| checkable.contains(&v);
    if any(VerdictName::Contradicted) {
        VerdictName::Contradicted
    } else if checkable.iter().all(|v| *v == VerdictName::Uncertain) {
        VerdictName::Uncertain
    } else if checkable.iter().all(|v| *v == VerdictName::Supported) {
        VerdictName::Supported
    } else if !any(VerdictName::Supported) && !any(VerdictName::Partial) {
        VerdictName::Unsupported
    } else {
        VerdictName::Partial
    }
}

fn round(score: f32) -> f64 {
    (f64::from(score) * 10_000.0).round() / 10_000.0
}
