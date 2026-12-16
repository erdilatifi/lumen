use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::now_ms;
use lumen_store::{
    EvidenceShown, Judgement, Label, LabelStream, LabelType, Priority, ReviewMode, Role,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult};
use crate::access::Caller;
use crate::config::MAX_REVIEW_BUDGET;
use crate::engine::Engine;
use crate::review::{
    BUDGET_KEY, ReviewNext, ReviewProgress, ReviewSettings, grade, item_of, next as next_item,
    progress, settings as review_settings,
};

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

const MAX_SECONDS: f64 = 86_400.0;
const MAX_SPAN_SOURCE: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReviewLabel {
    Supported,
    Unsupported,
    Contradicted,
    Unsure,
}

impl From<ReviewLabel> for Label {
    fn from(l: ReviewLabel) -> Self {
        match l {
            ReviewLabel::Supported => Label::Supported,
            ReviewLabel::Unsupported => Label::Unsupported,
            ReviewLabel::Contradicted => Label::Contradicted,
            ReviewLabel::Unsure => Label::Unsure,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    Confirm,
    Dispute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum JudgementReason {
    WrongSource,
    MissingEvidence,
    Misread,
    Outdated,
    Other,
}

impl JudgementReason {
    fn as_str(self) -> &'static str {
        match self {
            JudgementReason::WrongSource => "wrong_source",
            JudgementReason::MissingEvidence => "missing_evidence",
            JudgementReason::Misread => "misread",
            JudgementReason::Outdated => "outdated",
            JudgementReason::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ReviewSpan {
    pub source: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct InlineJudgementBody {
    pub stance: Stance,
    pub reason: Option<JudgementReason>,
    pub span: Option<ReviewSpan>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InlineJudgementResult {
    pub judgement_id: String,
    pub claim_id: String,
    pub queued: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReviewLabelBody {
    pub label: ReviewLabel,
    pub evidence_shown: EvidenceShown,
    pub span: Option<ReviewSpan>,
    pub seconds: Option<f64>,
    #[serde(default)]
    pub several_claims: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReviewLabelled {
    pub progress: ReviewProgress,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReviewSettingsBody {
    pub daily_budget: u32,
}

fn conflict(detail: impl Into<String>) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, detail)
}

fn editor(caller: &Caller) -> ApiResult<()> {
    caller.require(Role::Editor)?;
    Ok(())
}

fn span_json(span: &ReviewSpan) -> ApiResult<Value> {
    if span.source.is_empty() || span.source.len() > MAX_SPAN_SOURCE || span.start >= span.end {
        return Err(ApiError::bad_request(
            "span needs a source and a start before its end",
        ));
    }
    Ok(json!({ "source": span.source, "start": span.start, "end": span.end }))
}

#[utoipa::path(post, path = "/v1/claims/{id}/judgements", params(("id" = String, Path)), request_body = InlineJudgementBody,
    responses((status = 201, description = "the inline judgement is stored and the claim is queued for blind review", body = InlineJudgementResult),
        (status = 404, description = "no such claim for this caller", body = super::error::Problem),
        (status = 409, description = "this caller already judged this claim inline", body = super::error::Problem)))]
pub async fn judge_claim(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<InlineJudgementBody>,
) -> ApiResult<(StatusCode, Json<InlineJudgementResult>)> {
    editor(&caller)?;
    let claim = e
        .store
        .claim(&id)?
        .filter(|c| e.sees(&caller, c.collection_id.as_deref()))
        .ok_or_else(|| ApiError::not_found("claim"))?;
    if body.stance == Stance::Confirm && body.reason.is_some() {
        return Err(ApiError::bad_request(
            "a reason is only given with a dispute",
        ));
    }
    let span = body.span.as_ref().map(span_json).transpose()?;
    let labeller = e.store.labeller_for_principal(&caller.principal())?;
    if e.store.inline_judgement(&claim.id, &labeller.id)?.is_some() {
        return Err(conflict("this claim already has your inline judgement"));
    }
    let label = match body.stance {
        Stance::Confirm => Label::Supported,
        Stance::Dispute => Label::Unsupported,
    };
    let shown = json!({
        "claim": claim.claim_text,
        "verdict": claim.verdict,
        "score": claim.score,
    });
    let mut judgement = Judgement::new(
        &claim.id,
        &labeller.id,
        label,
        ReviewMode::Inline,
        LabelStream::Nominated,
        shown,
    );
    judgement.reason = body.reason.map(|r| r.as_str().to_string());
    judgement.span = span;
    e.store.insert_judgement(&judgement)?;
    if body.stance == Stance::Dispute {
        let priority = Priority {
            dispute: true,
            ..Priority::default()
        };
        e.store
            .raise_active_probability(&claim.id, e.config.sampling.active_probability(&priority))?;
    }
    Ok((
        StatusCode::CREATED,
        Json(InlineJudgementResult {
            judgement_id: judgement.id,
            claim_id: claim.id,
            queued: true,
        }),
    ))
}

#[utoipa::path(get, path = "/v1/review/next",
    responses((status = 200, description = "the caller's next blind review item, or none when the queue is empty or today's budget is used; it never carries a verdict, score, model or other reviewers' judgements", body = ReviewNext)))]
pub async fn review_next(State(e): S, Extension(caller): C) -> ApiResult<Json<ReviewNext>> {
    editor(&caller)?;
    Ok(Json(next_item(&e, &caller)?))
}

fn valid_span(span: &ReviewSpan, item: &crate::review::ReviewItem) -> bool {
    span.start < span.end
        && item
            .sources
            .iter()
            .find(|s| s.id == span.source)
            .is_some_and(|s| span.end <= s.text.chars().count())
}

#[utoipa::path(post, path = "/v1/review/{item}/label", params(("item" = String, Path)), request_body = ReviewLabelBody,
    responses((status = 200, description = "the label is stored with review_mode blind and the shown record of exactly what the item contained", body = ReviewLabelled),
        (status = 400, description = "the span is not inside a shown source, or the time is not a number of seconds", body = super::error::Problem),
        (status = 404, description = "no such item for this caller", body = super::error::Problem),
        (status = 409, description = "the item was already labelled", body = super::error::Problem)))]
pub async fn review_label(
    State(e): S,
    Extension(caller): C,
    Path(item_id): Path<String>,
    Json(body): Json<ReviewLabelBody>,
) -> ApiResult<Json<ReviewLabelled>> {
    editor(&caller)?;
    let labeller = e.store.labeller_for_principal(&caller.principal())?;
    let row = e
        .store
        .review_item(&item_id)?
        .filter(|r| r.labeller_id == labeller.id)
        .ok_or_else(|| ApiError::not_found("review item"))?;
    if row.answered_at.is_some() {
        return Err(conflict("this item was already labelled"));
    }
    let item = item_of(&row).ok_or_else(|| ApiError::not_found("review item"))?;
    let span = match &body.span {
        Some(span) if !valid_span(span, &item) => {
            return Err(ApiError::bad_request(
                "span must lie inside one of the sources shown",
            ));
        }
        Some(span) => Some(span_json(span)?),
        None => None,
    };
    if body
        .seconds
        .is_some_and(|s| !s.is_finite() || !(0.0..=MAX_SECONDS).contains(&s))
    {
        return Err(ApiError::bad_request(
            "seconds must be a number between 0 and 86400",
        ));
    }
    let now = now_ms();
    let seconds = body
        .seconds
        .unwrap_or_else(|| (now - row.served_at).max(0) as f64 / 1000.0)
        .min(MAX_SECONDS);
    let label = Label::from(body.label);
    let control = row.is_control();
    let mut judgement = Judgement::new(
        &row.claim_id,
        &labeller.id,
        label,
        ReviewMode::Blind,
        row.stream,
        row.shown.clone(),
    );
    judgement.label_type = if control {
        LabelType::Control
    } else {
        LabelType::Human
    };
    judgement.span = span;
    judgement.seconds = Some(seconds);
    judgement.item_id = Some(row.id.clone());
    judgement.evidence_shown = Some(body.evidence_shown);
    judgement.reason = body.several_claims.then(|| "several_claims".to_string());
    judgement.created_at = now;
    let outcome = row
        .control_truth
        .as_deref()
        .filter(|_| control)
        .map(|truth| grade(truth, label));
    if !e.store.answer_review_item(&row.id, &judgement, outcome)? {
        return Err(conflict("this item was already labelled"));
    }
    let progress = progress(&e, &labeller)?;
    super::learn::refresh(e);
    Ok(Json(ReviewLabelled { progress }))
}

#[utoipa::path(get, path = "/v1/review/settings",
    responses((status = 200, body = ReviewSettings)))]
pub async fn get_review_settings(State(e): S) -> Json<ReviewSettings> {
    Json(review_settings(&e))
}

#[utoipa::path(put, path = "/v1/review/settings", request_body = ReviewSettingsBody,
    responses((status = 200, body = ReviewSettings),
        (status = 400, description = "the budget is above the maximum", body = super::error::Problem),
        (status = 403, description = "only the owner or an admin key in group '*' changes it", body = super::error::Problem)))]
pub async fn put_review_settings(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<ReviewSettingsBody>,
) -> ApiResult<Json<ReviewSettings>> {
    caller.require_everything()?;
    if body.daily_budget > MAX_REVIEW_BUDGET {
        return Err(ApiError::bad_request(format!(
            "daily_budget is at most {MAX_REVIEW_BUDGET}"
        )));
    }
    e.store
        .set_setting(BUDGET_KEY, &body.daily_budget.to_string())?;
    Ok(Json(review_settings(&e)))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ClaimRef {
    pub id: String,
    pub sentence_index: usize,
    pub stance: Option<Stance>,
    pub reason: Option<JudgementReason>,
}

fn reason_of(text: &str) -> Option<JudgementReason> {
    match text {
        "wrong_source" => Some(JudgementReason::WrongSource),
        "missing_evidence" => Some(JudgementReason::MissingEvidence),
        "misread" => Some(JudgementReason::Misread),
        "outdated" => Some(JudgementReason::Outdated),
        "other" => Some(JudgementReason::Other),
        _ => None,
    }
}

#[utoipa::path(get, path = "/v1/traces/{id}/claims", params(("id" = String, Path)),
    responses((status = 200, description = "the checked claims of a trace with the caller's own inline judgement of each", body = Vec<ClaimRef>),
        (status = 404, description = "no such trace for this caller", body = super::error::Problem)))]
pub async fn trace_claims(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<ClaimRef>>> {
    e.readable_trace(&caller, &id)?;
    let labeller = e.store.labeller_by_principal(&caller.principal())?;
    let mut refs = Vec::new();
    for claim in e.store.claims_for_trace(&id)? {
        let judged = match &labeller {
            Some(l) => e.store.inline_judgement(&claim.id, &l.id)?,
            None => None,
        };
        refs.push(ClaimRef {
            id: claim.id,
            sentence_index: claim.sentence_index,
            stance: judged.as_ref().map(|j| match j.label {
                Label::Supported => Stance::Confirm,
                _ => Stance::Dispute,
            }),
            reason: judged.and_then(|j| j.reason).and_then(|r| reason_of(&r)),
        });
    }
    Ok(Json(refs))
}
