use std::collections::HashMap;
use std::sync::Arc;

use lumen_core::events::{ClaimCheck, ClaimStatus, Contradiction, EvidenceSpan};
use lumen_core::pack::Source;
use lumen_core::text::{CharMap, char_slice, content_words, token_count};
use lumen_core::traits::Verifier;
use lumen_core::types::Chunk;

use crate::claims::{
    Evidence, assess_cited, contradiction_cited, guard, is_number_token, profile, strip_citations,
    thresholds,
};
use crate::combine;
use crate::escalate::{Escalation, bound};
use crate::format::{
    EscalationInfo, EvidenceReport, Passage, Reason, Report, Request, SentenceReport,
    SentenceSignals, Summary, VerdictName, VerifierInfo,
};
use crate::request::{Limits, VerifyError, prepare};
use crate::typed::Glossary;
use crate::{DISTRIBUTION, FORMAT, exact, language, margin, typed};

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

pub struct Outcome {
    pub report: Report,
    pub quoted: usize,
    pub escalated: Vec<Escalated>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Judged {
    pub verdict: VerdictName,
    pub score: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Escalated {
    pub sentence: usize,
    pub fast: Judged,
    pub accurate: Judged,
}

pub struct Checker {
    pub verifier: Arc<dyn Verifier>,
    pub backend_sha256: Option<String>,
    pub margin: f32,
    pub typed: Vec<Contradiction>,
    pub glossary: Arc<Glossary>,
    pub escalation: Option<Escalation>,
}

#[derive(Clone)]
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
        let margin = margin::for_backend(verifier.id(), verifier.tuning());
        Self {
            verifier,
            backend_sha256,
            margin,
            typed: typed::SHIPPED.to_vec(),
            glossary: Arc::default(),
            escalation: None,
        }
    }

    pub fn info(&self, assurance: Option<&str>, escalation_sha256: Option<String>) -> VerifierInfo {
        let mut info = verifier_info(
            self.verifier.id(),
            self.backend_sha256.clone(),
            round(self.margin),
            (assurance == Some("high")).then(|| "high".to_string()),
        );
        info.escalation = self.escalation.as_ref().map(|e| EscalationInfo {
            backend: e.verifier.id().to_string(),
            backend_sha256: escalation_sha256,
            low: bound(e.low),
            high: bound(e.high),
            escalated: 0,
        });
        info
    }

    pub fn check(&self, request: &Request, limits: &Limits) -> Result<Outcome, VerifyError> {
        if request.is_exact() {
            return Ok(Outcome {
                report: check_exact(request, limits)?,
                quoted: 0,
                escalated: Vec::new(),
            });
        }
        let escalation = match (request.is_high(), &self.escalation) {
            (true, None) => {
                return Err(VerifyError::Invalid(
                    "options.assurance \"high\" needs a cascade".into(),
                ));
            }
            (true, Some(escalation)) => Some(escalation),
            (false, _) => None,
        };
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
                let skipped = skip(english, &claim);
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
        let mut raw = judge_all(self.verifier.as_ref(), &sentences, &corpus, question)?;
        let mut by_large = vec![false; sentences.len()];
        let mut first: Vec<(usize, ClaimCheck)> = Vec::new();
        let mut large: Option<Arc<dyn Verifier>> = None;
        let mut info = None;
        if let Some(escalation) = escalation {
            let picked: Vec<usize> = raw
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    c.as_ref()
                        .is_some_and(|c| escalation.routes(round(c.score)))
                })
                .map(|(i, _)| i)
                .collect();
            let mut sha = None;
            if !picked.is_empty() {
                let (verifier, digest) = escalation.verifier.get()?;
                let subset: Vec<Sentence> = picked.iter().map(|&i| sentences[i].clone()).collect();
                let rejudged = judge_all(verifier.as_ref(), &subset, &corpus, question)?;
                for (&i, check) in picked.iter().zip(rejudged) {
                    if let Some(fast) = std::mem::replace(&mut raw[i], check) {
                        first.push((i, typed::apply(fast, &self.glossary, &self.typed)));
                    }
                    by_large[i] = true;
                }
                sha = digest;
                large = Some(verifier);
            }
            info = Some(EscalationInfo {
                backend: escalation.verifier.id().to_string(),
                backend_sha256: sha,
                low: bound(escalation.low),
                high: bound(escalation.high),
                escalated: picked.len(),
            });
        }
        let checks: Vec<Option<ClaimCheck>> = raw
            .into_iter()
            .map(|c| c.map(|c| typed::apply(c, &self.glossary, &self.typed)))
            .collect();
        let quoted = checks
            .iter()
            .flatten()
            .filter(|c| c.status == Some(ClaimStatus::Quoted))
            .count();
        let small = Cut::of(self.verifier.as_ref(), self.margin);
        let big = large
            .as_ref()
            .map(|v| Cut::of(v.as_ref(), margin::for_backend(v.id(), v.tuning())));
        let map = CharMap::new(&request.answer);
        let mut summary = Summary::default();
        let decide = |check: &ClaimCheck, cut: &Cut, sentence: &Sentence| {
            let (mut verdict, low) = verdict(check, cut.supported);
            let mut reasons = reasons(check, verdict, low, cut.partial);
            let mut probability = None;
            let mut signals = None;
            let model = combine::for_backend(&cut.backend);
            if model.is_some() || request.options.signals == Some(true) {
                let seen = profile(
                    &sentence.claim,
                    &corpus.sources,
                    &corpus.chunks,
                    &sentence.cited,
                );
                let found = combine::Signals {
                    score: round(check.score),
                    novel_number: seen.novel_number,
                    novel_mass: (f64::from(seen.novel_mass) * 1e6).round() / 1e6,
                };
                if request.options.signals == Some(true) {
                    signals = Some(SentenceSignals {
                        score: found.score,
                        novel_number: found.novel_number,
                        novel_mass: found.novel_mass,
                    });
                }
                if let Some(model) = model {
                    let (next, p) = model.apply(&found, verdict, &mut reasons);
                    probability = Some(p);
                    verdict = next;
                }
            }
            (verdict, reasons, probability, signals)
        };
        let reports: Vec<SentenceReport> = sentences
            .iter()
            .zip(checks)
            .map(|(sentence, check)| {
                let cut = match &big {
                    Some(big) if by_large[sentence.index] => big,
                    _ => &small,
                };
                let backend = (info.is_some() && check.is_some()).then(|| cut.backend.clone());
                let mut probability = None;
                let mut signals = None;
                let (verdict, score, reasons, evidence) = match check {
                    None => (
                        VerdictName::Uncertain,
                        0.0,
                        sentence.skipped.into_iter().collect(),
                        Vec::new(),
                    ),
                    Some(check) => {
                        let (verdict, reasons, p, found) = decide(&check, cut, sentence);
                        probability = p;
                        signals = found;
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
                    probability,
                    reasons,
                    evidence,
                    backend,
                    signals,
                }
            })
            .collect();
        let escalated = first
            .iter()
            .filter_map(|(i, fast)| {
                let report = reports.get(*i)?;
                Some(Escalated {
                    sentence: report.index,
                    fast: Judged {
                        verdict: decide(fast, &small, &sentences[*i]).0,
                        score: round(fast.score),
                    },
                    accurate: Judged {
                        verdict: report.verdict,
                        score: report.score,
                    },
                })
            })
            .collect();
        let mut verifier = verifier_info(
            self.verifier.id(),
            self.backend_sha256.clone(),
            round(self.margin),
            request.is_high().then(|| "high".to_string()),
        );
        verifier.escalation = info;
        Ok(Outcome {
            report: assemble(request, verifier, reports, summary),
            quoted,
            escalated,
        })
    }
}

struct Cut {
    backend: String,
    supported: f32,
    partial: f32,
}

impl Cut {
    fn of(verifier: &dyn Verifier, margin: f32) -> Self {
        let t = thresholds(verifier.id(), verifier.tuning());
        Self {
            backend: verifier.id().to_string(),
            supported: t.supported + margin,
            partial: t.partial,
        }
    }
}

pub fn check_exact(request: &Request, limits: &Limits) -> Result<Report, VerifyError> {
    let prepared = prepare(request, limits)?;
    let forms: Vec<exact::PassageForm> = prepared
        .passages
        .iter()
        .map(|p| exact::PassageForm::new(&p.text))
        .collect();
    let english = language::is_english(&request.answer, request.options.language.as_deref());
    let held: Vec<&str> = prepared
        .sentences
        .iter()
        .map(|&(s, e)| &request.answer[s..e])
        .collect();
    let known = exact::known(request.question.as_deref().unwrap_or(""), &request.answer);
    let every: Vec<usize> = (0..prepared.passages.len()).collect();
    let map = CharMap::new(&request.answer);
    let mut summary = Summary::default();
    let reports: Vec<SentenceReport> = prepared
        .sentences
        .iter()
        .zip(&prepared.cited)
        .enumerate()
        .map(|(index, (&bytes, cited))| {
            let (verdict, score, reasons, evidence) =
                match skip(english, &strip_citations(held[index])) {
                    Some(reason) => (VerdictName::Uncertain, 0.0, vec![reason], Vec::new()),
                    None => {
                        let allowed = cited
                            .as_ref()
                            .map_or_else(|| every.clone(), |ids| allowed(ids, &prepared.passages));
                        let decision = exact::decide(&held, index, &forms, &allowed, &known);
                        let verdict = if decision.reasons.is_empty() {
                            VerdictName::Supported
                        } else {
                            VerdictName::Uncertain
                        };
                        let score = if decision.occurrences.is_empty() {
                            0.0
                        } else {
                            1.0
                        };
                        let evidence = decision
                            .occurrences
                            .iter()
                            .map(|o| exact_evidence(o, &prepared.passages[o.passage]))
                            .collect();
                        (verdict, score, decision.reasons, evidence)
                    }
                };
            summary.add(verdict);
            SentenceReport {
                index,
                start: map.to_char(bytes.0),
                end: map.to_char(bytes.1),
                text: held[index].to_string(),
                verdict,
                score,
                probability: None,
                reasons,
                evidence,
                backend: None,
                signals: None,
            }
        })
        .collect();
    let verifier = verifier_info("exact", None, 0.0, Some("exact".to_string()));
    Ok(assemble(request, verifier, reports, summary))
}

fn allowed(ids: &[String], passages: &[Passage]) -> Vec<usize> {
    let mut out: Vec<usize> = ids
        .iter()
        .filter_map(|id| passages.iter().position(|p| &p.id == id))
        .collect();
    out.sort_unstable();
    out
}

fn exact_evidence(occurrence: &exact::Occurrence, passage: &Passage) -> EvidenceReport {
    let (start, end) = (occurrence.start, occurrence.end);
    EvidenceReport {
        passage: passage.id.clone(),
        start,
        end,
        quote: char_slice(&passage.text, start, end).to_string(),
        score: 1.0,
        source: passage.source.clone(),
        revision: passage.revision.clone(),
        source_start: passage.offset.map(|o| o + start),
        source_end: passage.offset.map(|o| o + end),
    }
}

fn skip(english: bool, claim: &str) -> Option<Reason> {
    if !english {
        Some(Reason::UnsupportedLanguage)
    } else if !checkable(claim) {
        Some(Reason::NotCheckable)
    } else {
        None
    }
}

fn verifier_info(
    backend: &str,
    backend_sha256: Option<String>,
    uncertain_margin: f64,
    assurance: Option<String>,
) -> VerifierInfo {
    VerifierInfo {
        name: DISTRIBUTION.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        backend: backend.to_string(),
        backend_sha256,
        calibration: None,
        mode: "default".to_string(),
        uncertain_margin,
        assurance,
        escalation: None,
    }
}

fn assemble(
    request: &Request,
    verifier: VerifierInfo,
    reports: Vec<SentenceReport>,
    summary: Summary,
) -> Report {
    let verified_text = reports
        .iter()
        .filter(|s| s.verdict == VerdictName::Supported)
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    Report {
        format: FORMAT.to_string(),
        id: request.id.clone(),
        verifier,
        status: status(&reports),
        sentences: reports,
        summary,
        verified_text,
        certificate: None,
    }
}

fn judge_all(
    verifier: &dyn Verifier,
    sentences: &[Sentence],
    corpus: &Corpus,
    question: &str,
) -> Result<Vec<Option<ClaimCheck>>, VerifyError> {
    sentences
        .iter()
        .map(|s| {
            s.skipped
                .is_none()
                .then(|| judge(verifier, s, corpus, question))
                .transpose()
        })
        .collect()
}

fn judge(
    verifier: &dyn Verifier,
    sentence: &Sentence,
    corpus: &Corpus,
    question: &str,
) -> Result<ClaimCheck, VerifyError> {
    if let Some(found) = contradiction_cited(
        sentence.index,
        &sentence.claim,
        sentence.bytes,
        &corpus.sources,
        &corpus.chunks,
        sentence.cited.clone(),
    ) {
        return Ok(found);
    }
    assess_cited(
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
    )
    .map(guard)
    .map_err(|e| VerifyError::Failed(format!("the checker failed: {e}")))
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
            Contradiction::Unit => Reason::UnitMismatch,
            Contradiction::Date => Reason::DateMismatch,
            Contradiction::Version => Reason::VersionMismatch,
            Contradiction::Identifier => Reason::IdentifierMismatch,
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
