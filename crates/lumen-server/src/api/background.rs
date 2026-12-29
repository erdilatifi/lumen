use std::sync::Arc;

use axum::extract::State;
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::ApiResult;
use crate::access::Caller;
use crate::engine::Engine;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct BackgroundWork {
    pub paused: bool,
}

#[utoipa::path(get, path = "/v1/background", responses((status = 200, body = BackgroundWork)))]
pub async fn background_work(State(e): S, Extension(caller): C) -> ApiResult<Json<BackgroundWork>> {
    caller.require_everything()?;
    Ok(Json(BackgroundWork {
        paused: e.background_paused(),
    }))
}

#[utoipa::path(put, path = "/v1/background", request_body = BackgroundWork, responses((status = 200, body = BackgroundWork)))]
pub async fn set_background_work(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<BackgroundWork>,
) -> ApiResult<Json<BackgroundWork>> {
    caller.require_everything()?;
    if body.paused {
        e.pause_background()?;
    } else {
        e.resume_background()?;
    }
    Ok(Json(BackgroundWork {
        paused: e.background_paused(),
    }))
}
