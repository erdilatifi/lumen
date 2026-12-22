use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::now_ms;
use lumen_store::{ClaimRecord, Role, ShareConsent};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult};
use crate::access::Caller;
use crate::engine::Engine;
use crate::share::{
    Assessment, LICENCE_ID, LICENCE_TEXT, Policy, Rejection, assess_claim, clean_terms,
};

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShareState {
    NotShared,
    Shared,
    Stale,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShareItem {
    pub claim_id: String,
    pub claim: String,
    pub evidence: Vec<String>,
    pub label: String,
    pub model: String,
    pub reliability: String,
    pub redactor: String,
    pub found: BTreeMap<String, usize>,
    pub possible_names: Vec<String>,
    pub redact: Vec<String>,
    pub content_hash: String,
    pub state: ShareState,
    pub waiting_for: usize,
    pub blocked: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShareLicence {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShareList {
    pub licence: ShareLicence,
    pub claims: Vec<ShareItem>,
    pub awaiting_trust: usize,
    pub pending_withdrawals: usize,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SharePreviewBody {
    #[serde(default)]
    pub redact: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ShareConsentBody {
    pub licence: String,
    pub content_hash: String,
    #[serde(default)]
    pub redact: Vec<String>,
}

fn item(a: Assessment, labeller: &str) -> ShareItem {
    let mine = a
        .consents
        .iter()
        .find(|c| c.labeller_id == labeller && c.licence == LICENCE_ID);
    let state = match mine {
        None => ShareState::NotShared,
        Some(c) if c.content_hash == a.content_hash => ShareState::Shared,
        Some(_) => ShareState::Stale,
    };
    let waiting_for = a
        .reviewers
        .iter()
        .filter(|r| *r != labeller)
        .filter(|r| {
            !a.consents.iter().any(|c| {
                c.labeller_id == **r && c.licence == LICENCE_ID && c.content_hash == a.content_hash
            })
        })
        .count();
    ShareItem {
        claim_id: a.claim_id,
        claim: a.claim,
        evidence: a.evidence,
        label: a.label.to_string(),
        model: a.model,
        reliability: a.reliability.to_string(),
        redactor: a.redactor.to_string(),
        found: a.found,
        possible_names: a.names,
        redact: a.terms,
        content_hash: a.content_hash,
        state,
        waiting_for,
        blocked: a.rejection.map(|r| r.reason().to_string()),
    }
}

fn reviewer(e: &Engine, caller: &Caller, claim_id: &str) -> ApiResult<(ClaimRecord, String)> {
    caller.require(Role::Editor)?;
    let claim = e
        .store
        .claim(claim_id)?
        .filter(|c| e.sees(caller, c.collection_id.as_deref()))
        .ok_or_else(|| ApiError::not_found("claim"))?;
    let labeller = e
        .store
        .labeller_by_principal(&caller.principal())?
        .map(|l| l.id)
        .filter(|id| {
            e.store
                .share_votes(claim_id)
                .is_ok_and(|votes| votes.iter().any(|v| v.labeller_id == *id))
        })
        .ok_or_else(|| ApiError::not_found("claim you reviewed"))?;
    Ok((claim, labeller))
}

#[utoipa::path(get, path = "/v1/share/claims",
    responses((status = 200, description = "the caller's reviewed claims that have a trusted label or a consent, redacted exactly as they would be packaged, and how many reviewed claims still wait for a trusted label; nothing is sent anywhere", body = ShareList)))]
pub async fn share_claims(State(e): S, Extension(caller): C) -> ApiResult<Json<ShareList>> {
    caller.require(Role::Editor)?;
    let mut claims = Vec::new();
    let mut awaiting_trust = 0;
    if let Some(labeller) = e.store.labeller_by_principal(&caller.principal())? {
        let policy = Policy::load(&e.store)?;
        let trusted: HashSet<String> = e
            .store
            .share_trusted()?
            .into_iter()
            .map(|t| t.claim_id)
            .collect();
        let consented: HashSet<String> = e.store.share_consented_claims()?.into_iter().collect();
        for id in e.store.share_reviewed(&labeller.id)? {
            let visible = e
                .store
                .claim(&id)?
                .is_some_and(|c| e.sees(&caller, c.collection_id.as_deref()));
            if !visible {
                continue;
            }
            if trusted.contains(&id) || consented.contains(&id) {
                claims.push(item(
                    assess_claim(&e.store, &policy, &id, None)?,
                    &labeller.id,
                ));
            } else {
                awaiting_trust += 1;
            }
        }
    }
    let pending_withdrawals = match caller.sees_everything() {
        true => e
            .store
            .share_ledger()?
            .iter()
            .filter(|r| r.withdraw_requested_at.is_some() && r.withdrawal_id.is_none())
            .count(),
        false => 0,
    };
    Ok(Json(ShareList {
        licence: ShareLicence {
            id: LICENCE_ID.to_string(),
            text: LICENCE_TEXT.to_string(),
        },
        claims,
        awaiting_trust,
        pending_withdrawals,
    }))
}

#[utoipa::path(post, path = "/v1/claims/{id}/share", params(("id" = String, Path)), request_body = SharePreviewBody,
    responses((status = 200, description = "a preview with these redaction terms; nothing is stored", body = ShareItem),
        (status = 404, description = "no claim this caller reviewed", body = super::error::Problem)))]
pub async fn share_preview(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<SharePreviewBody>,
) -> ApiResult<Json<ShareItem>> {
    let (_, labeller) = reviewer(&e, &caller, &id)?;
    let terms = clean_terms(&body.redact)?;
    let policy = Policy::load(&e.store)?;
    let assessment = assess_claim(&e.store, &policy, &id, Some((&labeller, &terms)))?;
    Ok(Json(item(assessment, &labeller)))
}

#[utoipa::path(put, path = "/v1/claims/{id}/consent", params(("id" = String, Path)), request_body = ShareConsentBody,
    responses((status = 200, description = "consent is recorded for exactly the previewed text", body = ShareItem),
        (status = 404, description = "no claim this caller reviewed", body = super::error::Problem),
        (status = 409, description = "the text, the label or the redactor changed since the preview, the licence is not the current one, or the claim may not be shared", body = super::error::Problem)))]
pub async fn share_consent(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
    Json(body): Json<ShareConsentBody>,
) -> ApiResult<Json<ShareItem>> {
    let (_, labeller) = reviewer(&e, &caller, &id)?;
    let conflict = |detail: &str| ApiError::new(StatusCode::CONFLICT, detail);
    if body.licence != LICENCE_ID {
        return Err(conflict(
            "read the current licence and consent to it by its id",
        ));
    }
    let terms = clean_terms(&body.redact)?;
    let policy = Policy::load(&e.store)?;
    let preview = assess_claim(&e.store, &policy, &id, Some((&labeller, &terms)))?;
    if let Some(rejection) = preview.rejection {
        return Err(conflict(rejection.reason()));
    }
    if preview.content_hash != body.content_hash {
        return Err(conflict(Rejection::StaleConsent.reason()));
    }
    e.store.give_share_consent(&ShareConsent {
        claim_id: id.clone(),
        labeller_id: labeller.clone(),
        content_hash: preview.content_hash,
        redactions: terms,
        licence: LICENCE_ID.to_string(),
        consented_at: now_ms(),
    })?;
    let assessment = assess_claim(&e.store, &policy, &id, None)?;
    Ok(Json(item(assessment, &labeller)))
}

#[utoipa::path(delete, path = "/v1/claims/{id}/consent", params(("id" = String, Path)),
    responses((status = 204, description = "consent is withdrawn; an already packaged record is queued for a signed withdrawal request"),
        (status = 404, description = "no claim this caller reviewed", body = super::error::Problem)))]
pub async fn share_withdraw(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let (_, labeller) = reviewer(&e, &caller, &id)?;
    e.store
        .withdraw_share_consent(&id, Some(&labeller), now_ms())?;
    Ok(StatusCode::NO_CONTENT)
}
