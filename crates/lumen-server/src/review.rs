use lumen_core::{Result, now_ms};
use lumen_store::{
    Candidate, ClaimRecord, Label, LabelStream, Labeller, ReviewItemRow, TraceRecord, unit,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use crate::access::Caller;
use crate::config::MAX_REVIEW_BUDGET;
use crate::engine::Engine;
use crate::mutate::{entities_of, mutants, normalise, occurs_in};

pub const BUDGET_KEY: &str = "review.daily_budget";
const SCAN: usize = 1000;
const TRIES: usize = 40;
const DAY_MS: i64 = 86_400_000;
const MIN_QUOTE: usize = 12;
const MAX_QUOTE: usize = 300;
const SUPPORTED: &str = "supported";
const UNSUPPORTED: &str = "unsupported";
const POSITIVE: &str = "positive";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ReviewSource {
    pub id: String,
    pub title: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ReviewItem {
    pub id: String,
    pub claim: String,
    pub sources: Vec<ReviewSource>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct ReviewProgress {
    pub answered_today: u32,
    pub budget: u32,
    pub remaining: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct ReviewNext {
    pub item: Option<ReviewItem>,
    pub progress: ReviewProgress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct ReviewSettings {
    pub daily_budget: u32,
    pub default_daily_budget: u32,
    pub max_daily_budget: u32,
}

struct Evidence {
    sources: Vec<ReviewSource>,
    quotes: Vec<String>,
}

pub fn daily_budget(e: &Engine) -> u32 {
    e.store
        .setting(BUDGET_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.parse::<u32>().ok())
        .map_or(e.config.review.daily_budget, |v| v.min(MAX_REVIEW_BUDGET))
}

pub fn settings(e: &Engine) -> ReviewSettings {
    ReviewSettings {
        daily_budget: daily_budget(e),
        default_daily_budget: e.config.review.daily_budget,
        max_daily_budget: MAX_REVIEW_BUDGET,
    }
}

pub fn day_start(now: i64) -> i64 {
    now - now.rem_euclid(DAY_MS)
}

pub fn progress(e: &Engine, labeller: &Labeller) -> Result<ReviewProgress> {
    let budget = daily_budget(e);
    let answered = e
        .store
        .review_answered_since(&labeller.id, day_start(now_ms()))?
        .min(u32::MAX as usize) as u32;
    Ok(ReviewProgress {
        answered_today: answered,
        budget,
        remaining: budget.saturating_sub(answered),
    })
}

pub fn grade(truth: &str, label: Label) -> &'static str {
    match (truth, label) {
        (_, Label::Unsure) => "unsure",
        (SUPPORTED, Label::Supported) => "correct",
        (UNSUPPORTED, Label::Unsupported | Label::Contradicted) => "correct",
        _ => "incorrect",
    }
}

fn stream_rank(stream: LabelStream) -> u8 {
    match stream {
        LabelStream::Control => 0,
        LabelStream::Audit => 1,
        LabelStream::Active => 2,
        LabelStream::Nominated => 3,
    }
}

fn stream_of(c: &Candidate) -> Option<LabelStream> {
    if c.claim.audit_drawn() {
        Some(LabelStream::Audit)
    } else if c.claim.active_drawn() {
        Some(LabelStream::Active)
    } else if c.nominated {
        Some(LabelStream::Nominated)
    } else {
        None
    }
}

fn payload(id: &str, claim: &str, sources: Vec<ReviewSource>) -> Value {
    serde_json::to_value(ReviewItem {
        id: id.to_string(),
        claim: claim.to_string(),
        sources,
    })
    .unwrap_or(Value::Null)
}

pub fn item_of(row: &ReviewItemRow) -> Option<ReviewItem> {
    serde_json::from_value(row.shown.clone()).ok()
}

fn slice(text: &str, from: usize, to: usize) -> String {
    text.chars()
        .skip(from)
        .take(to.saturating_sub(from))
        .collect()
}

fn first_sentence(text: &str) -> Option<String> {
    let text = text.trim();
    let end = text
        .char_indices()
        .find(|(i, c)| {
            matches!(c, '.' | '!' | '?')
                && text[i + c.len_utf8()..]
                    .chars()
                    .next()
                    .is_none_or(char::is_whitespace)
        })
        .map_or(text.len(), |(i, c)| i + c.len_utf8());
    let sentence = text[..end].trim().to_string();
    let length = sentence.chars().count();
    (MIN_QUOTE..=MAX_QUOTE)
        .contains(&length)
        .then_some(sentence)
}

fn evidence_of(e: &Engine, claim: &ClaimRecord, trace: &TraceRecord) -> Option<Evidence> {
    let mut sources: Vec<ReviewSource> = Vec::new();
    let mut quotes = Vec::new();
    for ev in &claim.evidence {
        let overlapping = trace
            .sources
            .iter()
            .find(|s| s.document_id == ev.source_id && s.start < ev.end && ev.start < s.end)
            .or_else(|| trace.sources.iter().find(|s| s.document_id == ev.source_id))?;
        if !sources.iter().any(|s| s.id == overlapping.tag) {
            let title = e
                .store
                .document(&overlapping.document_id)
                .ok()
                .flatten()
                .map(|d| d.title);
            sources.push(ReviewSource {
                id: overlapping.tag.clone(),
                title,
                text: overlapping.text.clone(),
            });
        }
        let from = ev.start.saturating_sub(overlapping.start);
        let to = ev.end.saturating_sub(overlapping.start);
        quotes.push(slice(&overlapping.text, from, to));
    }
    (!sources.is_empty()).then_some(Evidence { sources, quotes })
}

fn evidence_for(e: &Engine, claim: &ClaimRecord) -> Option<Evidence> {
    let trace = e.store.trace(&claim.trace_id).ok().flatten()?;
    evidence_of(e, claim, &trace)
}

fn real_item(e: &Engine, caller: &Caller, labeller: &Labeller) -> Result<Option<ReviewItemRow>> {
    let mut ranked: Vec<(LabelStream, Candidate)> = e
        .store
        .review_candidates(&labeller.id, SCAN)?
        .into_iter()
        .filter(|c| e.sees(caller, c.claim.collection_id.as_deref()))
        .filter_map(|c| stream_of(&c).map(|s| (s, c)))
        .collect();
    ranked.sort_by(|a, b| {
        stream_rank(a.0)
            .cmp(&stream_rank(b.0))
            .then(a.1.blind_labels.cmp(&b.1.blind_labels))
            .then(b.1.claim.created_at.cmp(&a.1.claim.created_at))
    });
    for (stream, candidate) in ranked.into_iter().take(TRIES) {
        let Some(evidence) = evidence_for(e, &candidate.claim) else {
            continue;
        };
        let mut row = ReviewItemRow::new(&labeller.id, &candidate.claim.id, stream, Value::Null);
        row.shown = payload(&row.id, &candidate.claim.claim_text, evidence.sources);
        return Ok(Some(row));
    }
    Ok(None)
}

fn clean_mutant(
    sentence: &str,
    pool: &[String],
    pick: u64,
    sources: &[ReviewSource],
) -> Option<(String, &'static str)> {
    mutants(sentence, pool, pick)
        .into_iter()
        .find(|(text, _, introduced)| {
            !sources
                .iter()
                .any(|s| occurs_in(introduced, &s.text) || occurs_in(text, &s.text))
        })
        .map(|(text, kind, _)| (text, kind.name()))
}

fn control_item(
    e: &Engine,
    caller: &Caller,
    labeller: &Labeller,
    served: usize,
) -> Result<Option<ReviewItemRow>> {
    let principal = caller.principal();
    let bases: Vec<ClaimRecord> = e
        .store
        .control_bases(&labeller.id, Some(&principal), SCAN)?
        .into_iter()
        .filter(|c| e.sees(caller, c.collection_id.as_deref()))
        .collect();
    if bases.is_empty() {
        return Ok(None);
    }
    let served = served.to_string();
    let parts = [labeller.id.as_str(), served.as_str()];
    let pool: Vec<String> = bases
        .iter()
        .flat_map(|c| entities_of(&c.claim_text))
        .collect();
    let start = (unit("review-base", &parts) * bases.len() as f64) as usize;
    let pick = (unit("review-pick", &parts) * 1_000_000.0) as u64;
    let negative_first = unit("review-kind", &parts) < 0.5;
    let already: Vec<String> = e
        .store
        .judged_claim_texts(&labeller.id)?
        .iter()
        .map(|t| normalise(t))
        .collect();
    for offset in 0..bases.len().min(TRIES) {
        let base = &bases[(start + offset) % bases.len()];
        let Some(evidence) = evidence_for(e, base) else {
            continue;
        };
        let attempts = if negative_first {
            [true, false]
        } else {
            [false, true]
        };
        for negative in attempts {
            let built = if negative {
                clean_mutant(&base.claim_text, &pool, pick, &evidence.sources)
                    .map(|(text, kind)| (text, kind, UNSUPPORTED))
            } else {
                evidence
                    .quotes
                    .iter()
                    .filter_map(|q| first_sentence(q))
                    .find(|q| !already.contains(&normalise(q)))
                    .map(|text| (text, POSITIVE, SUPPORTED))
            };
            let Some((text, kind, truth)) = built else {
                continue;
            };
            let mut row =
                ReviewItemRow::new(&labeller.id, &base.id, LabelStream::Control, Value::Null);
            row.control_kind = Some(kind.to_string());
            row.control_truth = Some(truth.to_string());
            row.shown = payload(&row.id, &text, evidence.sources.clone());
            return Ok(Some(row));
        }
    }
    Ok(None)
}

pub fn next(e: &Engine, caller: &Caller) -> Result<ReviewNext> {
    let labeller = e.store.labeller_for_principal(&caller.principal())?;
    let progress = progress(e, &labeller)?;
    if let Some(open) = e.store.open_review_item(&labeller.id)? {
        return Ok(ReviewNext {
            item: item_of(&open),
            progress,
        });
    }
    if progress.remaining == 0 {
        return Ok(ReviewNext {
            item: None,
            progress,
        });
    }
    let served = e.store.review_served(&labeller.id)?;
    let due = unit(
        "review-control",
        &[labeller.id.as_str(), served.to_string().as_str()],
    ) < e.config.review.control_share;
    let mut row = if due {
        control_item(e, caller, &labeller, served)?
    } else {
        None
    };
    if row.is_none() {
        row = real_item(e, caller, &labeller)?;
    }
    let Some(row) = row else {
        return Ok(ReviewNext {
            item: None,
            progress,
        });
    };
    let row = match e.store.insert_review_item(&row)? {
        true => row,
        false => e.store.open_review_item(&labeller.id)?.unwrap_or(row),
    };
    Ok(ReviewNext {
        item: item_of(&row),
        progress,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> Vec<ReviewSource> {
        vec![ReviewSource {
            id: "s1".into(),
            title: None,
            text: text.into(),
        }]
    }

    #[test]
    fn an_entity_swap_into_an_entity_the_source_names_is_rejected() {
        let pool = vec!["Berlin".to_string(), "Madrid".to_string()];
        let claim = "The team in London owns the repository.";
        let source = "The team in London owns the repository. Berlin and Paris also host teams.";
        for pick in 0..20 {
            let (text, _) = clean_mutant(claim, &pool, pick, &shown(source)).unwrap_or_default();
            assert!(
                !text.contains("Berlin") && !text.contains("Paris"),
                "{text}"
            );
        }
    }

    #[test]
    fn a_year_shift_landing_on_another_year_in_the_source_is_rejected() {
        let claim = "It was released in 2019.";
        let source = "It was released in 2019 and updated in 2020, 2021 and 2022.";
        for pick in 0..20 {
            if let Some((text, kind)) = clean_mutant(claim, &[], pick, &shown(source)) {
                assert_ne!(kind, "date", "{text}");
            }
        }
    }

    #[test]
    fn a_negation_the_source_already_states_is_rejected() {
        let claim = "The value is moved.";
        let source = "The value is not moved. The value is moved.";
        for pick in 0..20 {
            if let Some((text, _)) = clean_mutant(claim, &[], pick, &shown(source)) {
                assert_ne!(normalise(&text), normalise("The value is not moved."));
            }
        }
    }

    #[test]
    fn a_clean_mutant_still_passes() {
        let claim = "Rust 1.0 shipped in 2015.";
        let source = "Rust 1.0 shipped in 2015.";
        let (text, kind) = clean_mutant(claim, &[], 0, &shown(source)).unwrap();
        assert_eq!(kind, "date");
        assert!(!text.contains("2015"));
    }

    #[test]
    fn grading_treats_unsure_as_neither_right_nor_wrong() {
        assert_eq!(grade("supported", Label::Supported), "correct");
        assert_eq!(grade("supported", Label::Unsupported), "incorrect");
        assert_eq!(grade("supported", Label::Contradicted), "incorrect");
        assert_eq!(grade("unsupported", Label::Unsupported), "correct");
        assert_eq!(grade("unsupported", Label::Contradicted), "correct");
        assert_eq!(grade("unsupported", Label::Supported), "incorrect");
        assert_eq!(grade("supported", Label::Unsure), "unsure");
        assert_eq!(grade("unsupported", Label::Unsure), "unsure");
    }

    #[test]
    fn the_day_starts_at_utc_midnight() {
        assert_eq!(day_start(0), 0);
        assert_eq!(day_start(DAY_MS - 1), 0);
        assert_eq!(day_start(DAY_MS), DAY_MS);
        assert_eq!(day_start(3 * DAY_MS + 5), 3 * DAY_MS);
    }

    #[test]
    fn a_quote_is_the_first_sentence_of_the_span() {
        assert_eq!(
            first_sentence("  Each value has an owner. There can only be one.").as_deref(),
            Some("Each value has an owner.")
        );
        assert_eq!(first_sentence("short."), None);
        assert_eq!(
            first_sentence("a span without any end punctuation").as_deref(),
            Some("a span without any end punctuation")
        );
    }

    #[test]
    fn spans_are_cut_by_character_not_byte() {
        assert_eq!(slice("héllo wörld", 6, 11), "wörld");
        assert_eq!(slice("abc", 5, 9), "");
    }
}
