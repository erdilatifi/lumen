use std::fmt::Write;
use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::now_ms;
use lumen_store::{LOCAL_WORKSPACE, LimitAction, Period, SpendingLimit, UsageTotal};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult};
use super::routes::owner_only;
use crate::access::Caller;
use crate::engine::Engine;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Serialize, ToSchema)]
pub struct LimitView {
    #[serde(flatten)]
    pub limit: SpendingLimit,
    pub spent_usd: f64,
    pub calls_without_cost: u64,
    pub reached: bool,
}

#[derive(Serialize, ToSchema)]
pub struct UsageView {
    pub today: Vec<UsageTotal>,
    pub month: Vec<UsageTotal>,
    pub limits: Vec<LimitView>,
}

#[derive(Serialize, ToSchema)]
pub struct UsageSummary {
    pub text: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LimitBody {
    pub amount_usd: f64,
    pub action: LimitAction,
}

#[utoipa::path(get, path = "/v1/usage",
    responses((status = 200, body = UsageView), (status = 403, body = super::error::Problem)))]
pub async fn usage(State(e): S, Extension(caller): C) -> ApiResult<Json<UsageView>> {
    owner_only(&caller)?;
    let now = now_ms();
    let limits: Vec<LimitView> = e
        .store
        .spending_limits(LOCAL_WORKSPACE)?
        .into_iter()
        .map(|limit| {
            let spent = e
                .store
                .spent(LOCAL_WORKSPACE, &limit.connection_id, limit.period, now)?;
            Ok(LimitView {
                spent_usd: spent.usd,
                calls_without_cost: spent.calls_without_cost,
                reached: spent.usd >= limit.amount_usd,
                limit,
            })
        })
        .collect::<lumen_core::Result<_>>()?;
    Ok(Json(UsageView {
        today: e.store.usage_of(LOCAL_WORKSPACE, Period::Day, now)?,
        month: e.store.usage_of(LOCAL_WORKSPACE, Period::Month, now)?,
        limits,
    }))
}

#[utoipa::path(get, path = "/v1/usage/summary",
    responses((status = 200, body = UsageSummary), (status = 403, body = super::error::Problem)))]
pub async fn usage_summary(State(e): S, Extension(caller): C) -> ApiResult<Json<UsageSummary>> {
    owner_only(&caller)?;
    let activity = e.store.activity(LOCAL_WORKSPACE)?;
    let month = e.store.usage_of(LOCAL_WORKSPACE, Period::Month, now_ms())?;
    let mut text = format!("Lumen {}\n", env!("CARGO_PKG_VERSION"));
    for (name, count) in [
        ("days used", activity.days_used),
        ("questions asked", activity.questions),
        ("saved results", activity.results),
        ("collections", activity.collections),
        ("documents", activity.documents),
        (
            "model calls this month",
            month.iter().map(|t| t.calls).sum(),
        ),
    ] {
        let _ = writeln!(text, "{name}: {count}");
    }
    Ok(Json(UsageSummary { text }))
}

#[utoipa::path(put, path = "/v1/connections/{id}/limits/{period}",
    params(("id" = String, Path), ("period" = Period, Path)), request_body = LimitBody,
    responses((status = 204), (status = 400, body = super::error::Problem), (status = 404, body = super::error::Problem)))]
pub async fn set_limit(
    State(e): S,
    Extension(caller): C,
    Path((id, period)): Path<(String, Period)>,
    body: Result<Json<LimitBody>, JsonRejection>,
) -> ApiResult<StatusCode> {
    owner_only(&caller)?;
    let Json(body) = body.map_err(|rejection| {
        ApiError::new(
            rejection.status(),
            "the limit could not be read; send an amount and an action",
        )
    })?;
    e.store.set_spending_limit(
        LOCAL_WORKSPACE,
        &SpendingLimit {
            connection_id: id,
            period,
            amount_usd: body.amount_usd,
            action: body.action,
        },
    )?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/v1/connections/{id}/limits/{period}",
    params(("id" = String, Path), ("period" = Period, Path)),
    responses((status = 204), (status = 403, body = super::error::Problem)))]
pub async fn remove_limit(
    State(e): S,
    Extension(caller): C,
    Path((id, period)): Path<(String, Period)>,
) -> ApiResult<StatusCode> {
    owner_only(&caller)?;
    e.store
        .remove_spending_limit(LOCAL_WORKSPACE, &id, period)?;
    Ok(StatusCode::NO_CONTENT)
}
