use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use lumen_core::events::{
    ClaimCheck, ClaimStatus, Completeness, CompletenessStatus, EvidenceSpan, ReaderOutcome,
    SlotCheck, SupportStatus,
};
use lumen_core::pack::Source;
use lumen_core::question::Question;
use lumen_core::traits::ReadSpan;
use lumen_core::types::Verdict;

use crate::engine::Engine;
use crate::retrieve::{Retrieval, RetrieveRequest};

const PLAN_BUDGET: Duration = Duration::from_millis(600);
const MAX_RETRIES: usize = 2;
const READ_PASSAGES: usize = 4;

pub fn evidence_checks(question: &Question, sources: &[Source]) -> Vec<SlotCheck> {
    question
        .checked()
        .map(|slot| SlotCheck {
            slot: slot.clone(),
            in_evidence: sources.iter().any(|s| slot.found_in(&s.text)),
            in_answer: false,
            by_reader: false,
            retried: false,
        })
        .collect()
}

pub fn answer_checks(
    checks: &mut [SlotCheck],
    claims: &[ClaimCheck],
    reader: Option<&ReaderOutcome>,
) {
    for check in checks {
        check.by_reader =
            reader.is_some_and(|r| r.margin > 0.0 && check.slot.typed_in(&r.span.text));
        check.in_evidence |= check.by_reader;
        check.in_answer = claims
            .iter()
            .filter(|c| c.verdict == Verdict::Supported)
            .any(|c| {
                c.evidence
                    .iter()
                    .any(|e| check.slot.filled(&c.sentence, &e.text))
                    || c.answer_span
                        .as_ref()
                        .is_some_and(|a| check.slot.agrees(&c.sentence, &a.text))
            });
    }
}

pub fn completeness(slots: Vec<SlotCheck>) -> Option<Completeness> {
    let answered = slots.iter().filter(|s| s.in_answer).count();
    let status = match answered {
        _ if slots.is_empty() => return None,
        0 => CompletenessStatus::Missing,
        n if n == slots.len() => CompletenessStatus::Complete,
        _ => CompletenessStatus::Partial,
    };
    Some(Completeness { status, slots })
}

pub fn support(claims: &[ClaimCheck]) -> Option<SupportStatus> {
    let count = |v: Verdict| claims.iter().filter(|c| c.verdict == v).count();
    let status = if claims.is_empty() {
        return None;
    } else if claims
        .iter()
        .any(|c| c.status == Some(ClaimStatus::Contradicted))
    {
        SupportStatus::Contradicted
    } else if count(Verdict::Supported) == claims.len() {
        SupportStatus::Supported
    } else if count(Verdict::Unsupported) == claims.len() {
        SupportStatus::Unsupported
    } else {
        SupportStatus::Partial
    };
    Some(status)
}

pub fn best_read(
    model: &str,
    sources: &[Source],
    spans: &[Option<ReadSpan>],
) -> Option<ReaderOutcome> {
    sources
        .iter()
        .zip(spans)
        .filter_map(|(s, r)| {
            let r = r.as_ref()?;
            let text = s.text.get(r.start..r.end)?;
            let start = s.start + s.text[..r.start].chars().count();
            Some(ReaderOutcome {
                model: model.to_string(),
                margin: r.margin,
                span: EvidenceSpan {
                    source_tag: s.tag.clone(),
                    document_id: s.document_id.clone(),
                    revision: s.revision,
                    start,
                    end: start + text.chars().count(),
                    text: text.to_string(),
                    score: r.margin,
                },
                in_answer: false,
            })
        })
        .max_by(|a, b| a.margin.total_cmp(&b.margin))
}

pub fn locate(mut claim: ClaimCheck, reader: Option<&ReaderOutcome>) -> ClaimCheck {
    let overlaps = |r: &ReaderOutcome| {
        claim.evidence.iter().any(|e| {
            e.source_tag == r.span.source_tag && e.start < r.span.end && r.span.start < e.end
        })
    };
    if claim.verdict == Verdict::Supported
        && let Some(r) = reader.filter(|r| r.margin > 0.0 && overlaps(r))
    {
        claim.answer_span = Some(r.span.clone());
    }
    claim
}

impl Engine {
    pub async fn plan_evidence(
        self: &Arc<Self>,
        req: &RetrieveRequest,
        retrieval: &mut Retrieval,
        checks: &mut [SlotCheck],
    ) {
        let deadline = Instant::now() + PLAN_BUDGET;
        for check in checks
            .iter_mut()
            .filter(|c| !c.in_evidence)
            .take(MAX_RETRIES)
        {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            check.retried = true;
            let sub = RetrieveRequest {
                query: check.slot.query(),
                ..req.clone()
            };
            let Ok(Ok(found)) = tokio::time::timeout(left, self.retrieve(&sub)).await else {
                continue;
            };
            let known: HashSet<&String> = retrieval
                .sources
                .iter()
                .flat_map(|s| &s.chunk_ids)
                .collect();
            let fresh = found.sources.into_iter().find(|s| {
                !s.chunk_ids.iter().any(|c| known.contains(c)) && check.slot.found_in(&s.text)
            });
            let Some(mut source) = fresh else {
                continue;
            };
            source.tag = format!("S{}", retrieval.sources.len() + 1);
            for id in &source.chunk_ids {
                if let Some(chunk) = found.chunks.get(id) {
                    retrieval.chunks.insert(id.clone(), chunk.clone());
                }
            }
            retrieval.sources.push(source);
            check.in_evidence = true;
        }
        for check in checks.iter_mut().filter(|c| !c.in_evidence) {
            check.in_evidence = retrieval
                .sources
                .iter()
                .any(|s| check.slot.found_in(&s.text));
        }
    }

    pub async fn read_evidence(
        &self,
        id: &str,
        question: &str,
        sources: &[Source],
    ) -> Option<ReaderOutcome> {
        let reader = self.reader(id).await?;
        let top: Vec<Source> = sources.iter().take(READ_PASSAGES).cloned().collect();
        let (model, q) = (reader.clone(), question.to_string());
        let (spans, top) = tokio::task::spawn_blocking(move || {
            let passages: Vec<String> = top.iter().map(|s| s.text.clone()).collect();
            (model.read(&q, &passages), top)
        })
        .await
        .ok()?;
        let spans = spans
            .inspect_err(|e| tracing::warn!(reader = id, error = %e, "reader failed"))
            .ok()?;
        best_read(reader.id(), &top, &spans)
    }
}

#[cfg(test)]
mod tests {
    use lumen_core::question::analyze;

    use super::*;

    fn source(tag: &str, start: usize, text: &str) -> Source {
        Source {
            tag: tag.into(),
            document_id: "d".into(),
            revision: 1,
            chunk_ids: vec![format!("c{tag}")],
            start,
            end: start + text.chars().count(),
            text: text.into(),
            tokens: 10,
            score: 1.0,
        }
    }

    fn claim(sentence: &str, verdict: Verdict, evidence: &Source) -> ClaimCheck {
        ClaimCheck {
            sentence_index: 0,
            sentence: sentence.into(),
            start: 0,
            end: sentence.len(),
            cited: vec![evidence.tag.clone()],
            verdict,
            score: 0.9,
            evidence: vec![EvidenceSpan {
                source_tag: evidence.tag.clone(),
                document_id: evidence.document_id.clone(),
                revision: 1,
                start: evidence.start,
                end: evidence.end,
                text: evidence.text.clone(),
                score: 0.9,
            }],
            unmatched: vec![],
            status: None,
            answer_span: None,
            clause_decided: false,
            contradictions: Vec::new(),
            memory: None,
        }
    }

    const TIMEOUT: &str = "The request timeout defaults to 30 seconds.";

    #[test]
    fn slot_table_marks_evidence_and_answer() {
        let question = analyze("What is the default timeout?");
        let s = source("S1", 0, TIMEOUT);
        let mut checks = evidence_checks(&question, std::slice::from_ref(&s));
        assert!(checks[0].in_evidence);
        answer_checks(
            &mut checks,
            &[claim("The timeout is 30 seconds.", Verdict::Supported, &s)],
            None,
        );
        assert!(checks[0].in_answer);
        assert_eq!(
            completeness(checks).map(|c| c.status),
            Some(CompletenessStatus::Complete)
        );
    }

    #[test]
    fn wrong_value_or_unsupported_claim_leaves_the_slot_missing() {
        let question = analyze("What is the default timeout?");
        let s = source("S1", 0, TIMEOUT);
        let mut checks = evidence_checks(&question, std::slice::from_ref(&s));
        answer_checks(
            &mut checks,
            &[
                claim("The timeout is 60 seconds.", Verdict::Supported, &s),
                claim("The timeout is 30 seconds.", Verdict::Unsupported, &s),
            ],
            None,
        );
        assert_eq!(
            completeness(checks).map(|c| c.status),
            Some(CompletenessStatus::Missing)
        );
    }

    #[test]
    fn multi_part_answer_with_one_gap_is_partial() {
        let question = analyze("What is the default timeout, and how many retries are allowed?");
        assert_eq!(question.checked().count(), 2);
        let s = source("S1", 0, TIMEOUT);
        let mut checks = evidence_checks(&question, std::slice::from_ref(&s));
        answer_checks(
            &mut checks,
            &[claim("The timeout is 30 seconds.", Verdict::Supported, &s)],
            None,
        );
        let c = completeness(checks).expect("slots");
        assert_eq!(c.status, CompletenessStatus::Partial);
        assert!(c.slots.iter().any(|s| !s.in_answer));
    }

    #[test]
    fn no_typed_slots_means_no_completeness() {
        let question = analyze("How do I enable TLS?");
        assert!(completeness(evidence_checks(&question, &[])).is_none());
    }

    #[test]
    fn support_status_separates_contradiction_from_partial() {
        let s = source("S1", 0, TIMEOUT);
        let ok = claim("a", Verdict::Supported, &s);
        let weak = claim("b", Verdict::Unsupported, &s);
        let mut bad = weak.clone();
        bad.status = Some(ClaimStatus::Contradicted);
        assert_eq!(support(&[]), None);
        assert_eq!(
            support(std::slice::from_ref(&ok)),
            Some(SupportStatus::Supported)
        );
        assert_eq!(
            support(std::slice::from_ref(&weak)),
            Some(SupportStatus::Unsupported)
        );
        assert_eq!(support(&[ok.clone(), weak]), Some(SupportStatus::Partial));
        assert_eq!(support(&[ok, bad]), Some(SupportStatus::Contradicted));
    }

    #[test]
    fn best_read_maps_byte_offsets_to_document_chars() {
        let sources = [
            source("S1", 100, "Ünïcode first. Nothing here."),
            source("S2", 200, "Ünïcode: the timeout is 30 seconds."),
        ];
        let spans = [
            Some(ReadSpan {
                start: 0,
                end: 5,
                margin: -2.0,
            }),
            Some(ReadSpan {
                start: 26,
                end: 36,
                margin: 3.0,
            }),
        ];
        let read = best_read("reader", &sources, &spans).expect("span");
        assert_eq!(read.span.source_tag, "S2");
        assert_eq!(read.span.text, "30 seconds");
        assert_eq!(read.span.start, 200 + 24);
        assert_eq!(read.span.end, 200 + 34);
    }

    #[test]
    fn reader_span_attaches_to_supported_claims_citing_it_and_fills_slots() {
        let s = source("S1", 0, TIMEOUT);
        let read = best_read(
            "reader",
            std::slice::from_ref(&s),
            &[Some(ReadSpan {
                start: 32,
                end: 42,
                margin: 2.0,
            })],
        )
        .expect("span");
        let located = locate(
            claim("The timeout is 30 seconds.", Verdict::Supported, &s),
            Some(&read),
        );
        assert_eq!(
            located.answer_span.as_ref().map(|a| a.text.as_str()),
            Some("30 seconds")
        );
        let unsupported = locate(claim("x", Verdict::Unsupported, &s), Some(&read));
        assert!(unsupported.answer_span.is_none());
        let mut checks = evidence_checks(&analyze("What is the default timeout?"), &[]);
        assert!(!checks[0].in_evidence);
        answer_checks(&mut checks, &[], Some(&read));
        assert!(checks[0].by_reader && checks[0].in_evidence && !checks[0].in_answer);
    }
}
