use lumen_core::{Result, now_ms};
use lumen_store::{
    BANDS, Candidate, ClaimRecord, Label, LabelStream, Labeller, ReviewItemRow, ServedBands, Store,
    TraceRecord, unit,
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
const POOL_WEIGHT: f64 = 10.0;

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

pub(crate) struct Evidence {
    pub(crate) sources: Vec<ReviewSource>,
    pub(crate) quotes: Vec<String>,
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

pub(crate) fn evidence_of(
    store: &Store,
    claim: &ClaimRecord,
    trace: &TraceRecord,
) -> Option<Evidence> {
    let mut sources: Vec<ReviewSource> = Vec::new();
    let mut quotes = Vec::new();
    for ev in &claim.evidence {
        let overlapping = trace
            .sources
            .iter()
            .find(|s| s.document_id == ev.source_id && s.start < ev.end && ev.start < s.end)
            .or_else(|| trace.sources.iter().find(|s| s.document_id == ev.source_id))?;
        if !sources.iter().any(|s| s.id == overlapping.tag) {
            let title = store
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

pub(crate) fn evidence_for(e: &Engine, claim: &ClaimRecord) -> Option<Evidence> {
    let trace = e.store.trace(&claim.trace_id).ok().flatten()?;
    evidence_of(&e.store, claim, &trace)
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
            .then(b.1.flip.cmp(&a.1.flip))
            .then(a.1.blind_labels.cmp(&b.1.blind_labels))
            .then(b.1.claim.created_at.cmp(&a.1.claim.created_at))
    });
    for (stream, candidate) in ranked.into_iter().take(TRIES) {
        let Some(evidence) = evidence_for(e, &candidate.claim) else {
            continue;
        };
        let mut row = ReviewItemRow::new(&labeller.id, &candidate.claim.id, stream, Value::Null);
        row.difficulty_band = Some(band_of(&candidate.claim));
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
        .filter(|(text, _, introduced)| {
            !sources
                .iter()
                .any(|s| occurs_in(introduced, &s.text) || occurs_in(text, &s.text))
        })
        .min_by_key(|(text, _, _)| edit_size(sentence, text))
        .map(|(text, kind, _)| (text, kind.name()))
}

fn edit_size(original: &str, changed: &str) -> usize {
    let before = normalise(original);
    let after = normalise(changed);
    let before: Vec<&str> = before.split_whitespace().collect();
    let after: Vec<&str> = after.split_whitespace().collect();
    let removed = before.iter().filter(|w| !after.contains(w)).count();
    let added = after.iter().filter(|w| !before.contains(w)).count();
    removed + added
}

fn band_of(claim: &ClaimRecord) -> u8 {
    claim.band() as u8
}

fn shares(real: [u64; BANDS], pool: [u64; BANDS]) -> [f64; BANDS] {
    let pool_total: u64 = pool.iter().sum();
    let mut mass = [0.0; BANDS];
    for k in 0..BANDS {
        mass[k] = real[k] as f64;
        if pool_total > 0 {
            mass[k] += POOL_WEIGHT * pool[k] as f64 / pool_total as f64;
        }
    }
    let total: f64 = mass.iter().sum();
    if total <= 0.0 {
        return [1.0 / BANDS as f64; BANDS];
    }
    mass.map(|m| m / total)
}

fn pick_band(
    shares: &[f64; BANDS],
    served: &[u64; BANDS],
    available: &[bool; BANDS],
) -> Option<usize> {
    let planted: u64 = served.iter().sum();
    (0..BANDS)
        .filter(|&k| available[k])
        .map(|k| (k, shares[k] * (planted + 1) as f64 - served[k] as f64))
        .max_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
        .map(|(k, _)| k)
}

fn order_bases(bands: &[usize], chosen: usize, start: usize) -> Vec<usize> {
    let n = bands.len();
    let mut order: Vec<usize> = (0..n).map(|o| (start + o) % n.max(1)).collect();
    order.sort_by_key(|&i| bands[i].abs_diff(chosen));
    order
}

fn pool_bands(
    e: &Engine,
    caller: &Caller,
    labeller: &Labeller,
    served: &ServedBands,
) -> Result<[u64; BANDS]> {
    let mut pool = [0_u64; BANDS];
    if served.real.iter().sum::<u64>() >= POOL_WEIGHT as u64 {
        return Ok(pool);
    }
    for c in e
        .store
        .review_candidates(&labeller.id, SCAN)?
        .into_iter()
        .filter(|c| e.sees(caller, c.claim.collection_id.as_deref()))
        .filter(|c| stream_of(c).is_some())
    {
        pool[band_of(&c.claim) as usize] += 1;
    }
    Ok(pool)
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
    let served_bands = e.store.served_bands(&labeller.id)?;
    let mut available = [false; BANDS];
    for base in &bases {
        available[band_of(base) as usize] = true;
    }
    let queue = pool_bands(e, caller, labeller, &served_bands)?;
    let target = shares(served_bands.real, queue);
    let chosen = pick_band(&target, &served_bands.controls, &available).unwrap_or(0);
    let base_bands: Vec<usize> = bases.iter().map(|b| band_of(b) as usize).collect();
    let order = order_bases(&base_bands, chosen, start);
    let pick = (unit("review-pick", &parts) * 1_000_000.0) as u64;
    let negative_first = unit("review-kind", &parts) < 0.5;
    let already: Vec<String> = e
        .store
        .judged_claim_texts(&labeller.id)?
        .iter()
        .map(|t| normalise(t))
        .collect();
    for &index in order.iter().take(TRIES) {
        let base = &bases[index];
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
            row.difficulty_band = Some(band_of(base));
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
    use serde_json::json;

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

    #[test]
    fn picked_control_bands_follow_the_target_shares() {
        let target = [0.2, 0.3, 0.5];
        let mut served = [0_u64; BANDS];
        for _ in 0..300 {
            let k = pick_band(&target, &served, &[true; BANDS]).unwrap();
            served[k] += 1;
        }
        for k in 0..BANDS {
            let share = served[k] as f64 / 300.0;
            assert!((share - target[k]).abs() < 0.02, "{k} {share}");
        }
    }

    #[test]
    fn a_band_without_bases_is_never_picked() {
        let target = [0.2, 0.3, 0.5];
        let mut served = [0_u64; BANDS];
        for _ in 0..50 {
            let k = pick_band(&target, &served, &[true, true, false]).unwrap();
            assert_ne!(k, 2);
            served[k] += 1;
        }
        assert_eq!(pick_band(&target, &served, &[false; BANDS]), None);
    }

    #[test]
    fn the_target_blends_served_items_with_the_waiting_queue() {
        assert_eq!(shares([0; BANDS], [0; BANDS]), [1.0 / 3.0; BANDS]);
        let served = shares([10, 0, 0], [0, 0, 5]);
        assert!((served[0] - 0.5).abs() < 1e-9 && (served[2] - 0.5).abs() < 1e-9);
        let only_pool = shares([0; BANDS], [0, 4, 4]);
        assert!(only_pool[0].abs() < 1e-9 && (only_pool[1] - 0.5).abs() < 1e-9);
    }

    #[test]
    fn bases_come_in_the_chosen_band_first_then_the_nearest() {
        let bands = [0, 2, 1, 2, 0];
        let order = order_bases(&bands, 2, 1);
        assert_eq!(&order[..2], &[1, 3]);
        assert_eq!(bands[order[2]], 1);
        assert!(order_bases(&[], 1, 0).is_empty());
    }

    #[test]
    fn the_planted_mutant_is_the_smallest_clean_edit() {
        let claim = "The team in London shipped 12 builds in 2019.";
        let pool = vec!["Berlin".to_string(), "Madrid".to_string()];
        let source = shown(claim);
        for pick in 0..30 {
            let Some((text, _)) = clean_mutant(claim, &pool, pick, &source) else {
                continue;
            };
            let smallest = mutants(claim, &pool, pick)
                .into_iter()
                .filter(|(t, _, introduced)| !occurs_in(introduced, claim) && !occurs_in(t, claim))
                .map(|(t, _, _)| edit_size(claim, &t))
                .min()
                .unwrap();
            assert_eq!(edit_size(claim, &text), smallest, "{text}");
        }
    }

    fn claim_with(score: f64, scores: Value, backend: &str) -> ClaimRecord {
        let mut claim: ClaimRecord = serde_json::from_value(json!({
            "id": "c", "trace_id": "t", "collection_id": null, "sentence_index": 0,
            "claim_text": "x", "claim_hash": "h", "evidence": [], "evidence_hash": "e",
            "verdict": "supported", "score": score, "scores": {}, "model_id": "m",
            "backend": backend, "lumen_version": "v", "artefacts": {},
            "audit_p": 0.0, "active_p": 0.0, "created_at": 1
        }))
        .unwrap();
        claim.scores = scores;
        claim
    }

    #[test]
    fn a_recorded_cut_decides_the_band() {
        let at_half = claim_with(0.7, json!({"fast": {"score": 0.7, "cut": 0.5}}), "onnx");
        let at_sixty = claim_with(0.7, json!({"fast": {"score": 0.7, "cut": 0.6}}), "onnx");
        assert_eq!(band_of(&at_half), 1);
        assert_eq!(band_of(&at_sixty), 2);
    }

    #[test]
    fn a_row_without_a_cut_falls_back_to_the_registry_threshold() {
        let old_lexical = claim_with(0.66, json!({"lexical": {"score": 0.66}}), "lexical");
        let old_model = claim_with(
            0.6,
            json!({"fast": {"score": 0.6}}),
            "nli-deberta-v3-xsmall",
        );
        assert!((old_lexical.cut() - 0.6).abs() < 1e-12);
        assert!((old_model.cut() - 0.5).abs() < 1e-12);
        assert_eq!(band_of(&old_lexical), 2);
        assert_eq!(band_of(&old_model), 2);
        let far = claim_with(0.99, Value::Null, "nli-deberta-v3-xsmall");
        assert!(band_of(&far) < band_of(&old_model));
    }

    #[test]
    fn the_store_fallback_cuts_match_the_checkers_registry_defaults() {
        for id in [
            "lexical",
            "nli-deberta-v3-xsmall",
            "minicheck-roberta-large",
        ] {
            let t = lumen_verify::claims::thresholds(id, None);
            assert!(
                (lumen_store::registry_cut(id) - f64::from(t.supported)).abs() < 1e-6,
                "{id}"
            );
        }
    }
}
