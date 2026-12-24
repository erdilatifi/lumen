use std::time::Instant;

use lumen_core::abstain::{AbstainReason, Signals};
use lumen_core::events::{
    AnswerStatus, ClaimCheck, Completeness, CompletenessStatus, QueryEvent, RepairOutcome,
    RepairRecord, SlotCheck, SupportStatus,
};
use lumen_core::types::Verdict;
use lumen_verify::repair::released_text;
use tokio::sync::mpsc;

use super::check::Checked;
use super::compose::{Generation, refuses};
use super::find::Run;
use super::relate::about_the_sources;
use super::sections::has_unchecked;
use super::{WEAK_EVIDENCE_MESSAGE, ms, not_searched};
use crate::engine::Engine;
use crate::plan::{answer_checks, completeness, support};
use crate::repair::{Repairing, Rewriter};
use crate::verify::{coverage, dropped, judged};

pub(super) struct Verdicts {
    pub(super) status: AnswerStatus,
    pub(super) abstain_message: Option<String>,
    pub(super) confidence: f32,
    pub(super) coverage: Option<f32>,
    pub(super) support: Option<SupportStatus>,
    pub(super) completeness: Option<Completeness>,
    pub(super) repairs: Vec<RepairRecord>,
    pub(super) verified_answer: Option<String>,
    pub(super) dropped: Vec<usize>,
}

fn missing_slot(completeness: &Completeness, complete: bool) -> Option<&SlotCheck> {
    match (complete, completeness.status) {
        (true, CompletenessStatus::Missing) => completeness.slots.first(),
        (false, _) => completeness.slots.iter().find(|s| !s.in_answer),
        _ => None,
    }
}

fn supplied(completeness: &Completeness, repairs: &[RepairRecord]) -> Completeness {
    let accepted: Vec<ClaimCheck> = repairs
        .iter()
        .filter(|r| r.outcome == RepairOutcome::Repaired)
        .flat_map(|r| &r.attempts)
        .filter(|a| a.rejected.is_none())
        .flat_map(|a| a.checks.clone())
        .collect();
    let mut slots = completeness.slots.clone();
    answer_checks(&mut slots, &accepted, None);
    for (slot, original) in slots.iter_mut().zip(&completeness.slots) {
        slot.in_answer |= original.in_answer;
    }
    Completeness {
        status: completeness.status,
        slots,
    }
}

fn partial_note(answer: &str, completeness: &Completeness) -> Option<String> {
    let gaps: Vec<String> = completeness
        .slots
        .iter()
        .filter(|s| !s.in_answer)
        .map(|s| format!("No source gives {}.", s.slot.describe()))
        .collect();
    (!gaps.is_empty()).then(|| format!("{} {}", answer.trim_end(), gaps.join(" ")))
}

impl Run {
    fn abstain_message(&self, message: String) -> String {
        match self
            .setup
            .conversing
            .as_ref()
            .and_then(|c| not_searched(&c.unsearched))
        {
            Some(note) => format!("{note} The answer may be there."),
            None => message,
        }
    }

    pub(super) fn becomes_chat(&self, llm: &lumen_llm::LlmClient) -> bool {
        self.setup
            .conversing
            .as_ref()
            .is_some_and(|c| c.scope.automatic() && llm.generation_allowed(c.scope.text_policy))
            && !about_the_sources(&self.retrieval.query, &self.retrieval.sources)
    }
}

impl Engine {
    pub(super) async fn decide_before_generation(
        &self,
        run: &Run,
    ) -> lumen_core::Result<Option<(AbstainReason, String)>> {
        let unmentioned = match run.before.reason {
            Some(_) => None,
            None => self.unmentioned_term(&run.retrieval).await?,
        };
        Ok(run
            .before
            .reason
            .map(|r| (r, WEAK_EVIDENCE_MESSAGE.to_string()))
            .or_else(|| {
                unmentioned.map(|term| {
                    (
                        AbstainReason::UnmentionedTerm,
                        format!("The documents do not mention {term}."),
                    )
                })
            })
            .map(|(reason, message)| (reason, run.abstain_message(message))))
    }

    pub(super) async fn decide_answer(
        &self,
        run: &mut Run,
        generation: &Generation,
        answer: &str,
        failure: Option<&str>,
        checked: &mut Checked,
        tx: &mpsc::Sender<QueryEvent>,
    ) -> Verdicts {
        let pipeline = &run.setup.pipeline;
        let (verify, slots, complete) = (run.setup.verify, run.setup.slots, run.setup.complete);
        let relevance_min = run.setup.relevance_min;
        let relevance = checked.relevance;
        if let Some(r) = checked.reader.as_mut() {
            r.in_answer = checked.claims.iter().any(|c| c.answer_span.is_some());
        }
        let mut slot_checks = std::mem::take(&mut run.slot_checks);
        answer_checks(&mut slot_checks, &checked.claims, checked.reader.as_ref());
        let completeness = completeness(slot_checks);
        let support = verify.then(|| support(&checked.claims)).flatten();
        let missing = completeness
            .as_ref()
            .filter(|_| slots || complete)
            .and_then(|c| missing_slot(c, complete));
        let refused = refuses(answer);
        let automatic = run.setup.automatic();
        let strict = verify && pipeline.verify.strict;
        let partial =
            strict && (automatic || run.setup.req.partial.unwrap_or(pipeline.verify.partial));
        let coverage = coverage(&judged(&checked.claims, partial));
        let signals = Signals {
            coverage: coverage.or(verify.then_some(0.0)),
            reader_margin: checked.reader.as_ref().map(|r| r.margin),
            ..run.retrieval.signals
        };
        let post = run.calibration.after_generation(&signals);
        let none_supported = !checked
            .claims
            .iter()
            .any(|c| c.verdict == Verdict::Supported);
        let off_topic = relevance_min
            .zip(relevance)
            .is_some_and(|(min, best)| best < min);
        let plain = automatic
            && none_supported
            && has_unchecked(&checked.claims)
            && generation.served.is_some()
            && run.becomes_chat(&self.llm);
        let abstain = if failure.is_some() || (plain && !refused) {
            None
        } else if refused {
            Some((
                AbstainReason::NoEvidence,
                "The generator found no answer in the sources.".to_string(),
                serde_json::json!({ "reason": AbstainReason::NoEvidence, "stage": "generation" }),
            ))
        } else if (verify && !post.answer) || (strict && none_supported) {
            let message = if verify && !post.answer {
                "Most of this answer is not supported by the retrieved evidence."
            } else {
                "No sentence of this answer is fully supported by the retrieved evidence."
            }
            .to_string();
            let record = serde_json::json!({ "reason": AbstainReason::UnsupportedAnswer, "stage": "verification", "message": message });
            Some((AbstainReason::UnsupportedAnswer, message, record))
        } else if off_topic {
            let message =
                "The evidence supports this text, but it does not answer the question.".to_string();
            let record = serde_json::json!({ "reason": AbstainReason::OffTopic, "stage": "verification", "message": message, "relevance": relevance });
            Some((AbstainReason::OffTopic, message, record))
        } else {
            missing.map(|gap| {
                let message = format!(
                    "The question asks for {}; the evidence has none.",
                    gap.slot.describe()
                );
                let record = serde_json::json!({ "reason": AbstainReason::MissingSlot, "stage": "completeness", "message": message, "slot": gap.slot });
                (AbstainReason::MissingSlot, message, record)
            })
        };
        let confidence = post.confidence;
        let abstain_message = match abstain {
            Some((reason, message, record)) => {
                let message = run.abstain_message(message);
                let _ = tx
                    .send(QueryEvent::Abstain {
                        reason,
                        confidence,
                        message: message.clone(),
                    })
                    .await;
                run.trace.abstain = Some(record);
                Some(message)
            }
            None => None,
        };
        let abstained = abstain_message.is_some();
        let mixed = automatic && !abstained && has_unchecked(&checked.claims);
        let status = match (&failure, abstained, strict && !mixed) {
            (Some(_), _, _) => AnswerStatus::Failed,
            (None, true, _) => AnswerStatus::Abstained,
            (None, false, true) => AnswerStatus::Verified,
            (None, false, false) => AnswerStatus::Provisional,
        };
        let repairs = match (&pipeline.verify.repair, checked.checker.take()) {
            (Some(config), Some(checker)) if status == AnswerStatus::Verified && !automatic => {
                let repairing = Instant::now();
                let rewriter = generation
                    .served
                    .as_ref()
                    .filter(|_| self.llm.generation_allowed(generation.policy))
                    .map(|provider| Rewriter {
                        provider: provider.clone(),
                        policy: generation.policy,
                        model: generation.request.model.clone(),
                        label: generation.label.clone(),
                    });
                let records = Repairing {
                    config,
                    checker,
                    found: checked.reader.clone(),
                    llm: &self.llm,
                    rewriter,
                }
                .run(&checked.claims)
                .await;
                run.trace.timings.repair_ms = ms(repairing);
                records
            }
            _ => Vec::new(),
        };
        let verified_answer = (status == AnswerStatus::Verified)
            .then(|| released_text(answer, &checked.claims, &repairs));
        let dropped = if verified_answer.is_some() {
            let mut dropped = dropped(&checked.claims);
            dropped.retain(|i| {
                !repairs
                    .iter()
                    .any(|r| r.sentence_index == *i && r.outcome == RepairOutcome::Repaired)
            });
            dropped
        } else {
            Vec::new()
        };
        let noted = completeness.as_ref().filter(|c| {
            complete
                && !mixed
                && !abstained
                && failure.is_none()
                && c.status == CompletenessStatus::Partial
        });
        let repaired = repairs.iter().any(|r| r.outcome == RepairOutcome::Repaired);
        run.trace.completeness_note = noted
            .filter(|_| repaired)
            .and_then(|c| partial_note("", c))
            .map(|note| note.trim_start().to_string());
        let verified_answer = match noted {
            Some(c) => {
                let shown = verified_answer.as_deref().unwrap_or(answer);
                match partial_note(shown, &supplied(c, &repairs)) {
                    Some(text) => Some(text),
                    None => verified_answer,
                }
            }
            None => verified_answer,
        };
        Verdicts {
            status,
            abstain_message,
            confidence,
            coverage,
            support,
            completeness,
            repairs,
            verified_answer,
            dropped,
        }
    }
}
