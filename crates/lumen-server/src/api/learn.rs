use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::State;
use axum::{Extension, Json};
use lumen_core::now_ms;
use lumen_store::{
    DISPLAY, LabelSettings, LearnEvent, LearnSettings, LearnStatus, PROJECT_SCOPE, StoredArtefact,
};
use serde::Serialize;
use utoipa::ToSchema;

use super::error::ApiResult;
use crate::access::Caller;
use crate::engine::Engine;

const DISPLAY_EVENTS: [&str; 2] = ["display_withdrawn", "display_restored"];

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

static REFRESHING: AtomicBool = AtomicBool::new(false);
static PENDING: AtomicBool = AtomicBool::new(false);

pub(crate) fn refresh(engine: Arc<Engine>) {
    PENDING.store(true, Ordering::Release);
    if REFRESHING.swap(true, Ordering::AcqRel) {
        return;
    }
    tokio::task::spawn_blocking(move || {
        loop {
            while PENDING.swap(false, Ordering::AcqRel) {
                let store = &engine.store;
                let done = store
                    .recompute_labels(&LabelSettings::default())
                    .and_then(|_| store.learn(&LearnSettings::default(), now_ms()));
                if let Err(error) = done {
                    tracing::warn!(%error, "learning step failed");
                }
            }
            REFRESHING.store(false, Ordering::Release);
            if !PENDING.load(Ordering::Acquire) || REFRESHING.swap(true, Ordering::AcqRel) {
                break;
            }
        }
    });
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LearnArtefacts {
    pub artefacts: Vec<StoredArtefact>,
    pub events: Vec<LearnEvent>,
}

#[utoipa::path(get, path = "/v1/learn",
    responses((status = 200, description = "each collection's shipped and champion cut, risk interval and alarms", body = LearnStatus),
        (status = 403, description = "only the owner or an admin key in group '*' reads it", body = super::error::Problem)))]
pub async fn learn_status(State(e): S, Extension(caller): C) -> ApiResult<Json<LearnStatus>> {
    caller.require_everything()?;
    let mut status = e.store.learn_status(now_ms())?;
    if !e.config.consolidation.display_probability {
        status.scopes.iter_mut().for_each(|s| s.display = None);
    }
    Ok(Json(status))
}

#[utoipa::path(get, path = "/v1/learn/artefacts",
    responses((status = 200, description = "stored artefacts with their gate reports and recent events", body = LearnArtefacts),
        (status = 403, description = "only the owner or an admin key in group '*' reads it", body = super::error::Problem)))]
pub async fn learn_artefacts(State(e): S, Extension(caller): C) -> ApiResult<Json<LearnArtefacts>> {
    caller.require_everything()?;
    let mut artefacts = e.store.stored_artefacts()?;
    let mut events = e.store.learn_events(None, 100)?;
    artefacts.retain(|a| !a.scope.starts_with(PROJECT_SCOPE));
    events.retain(|event| !event.scope.starts_with(PROJECT_SCOPE));
    if !e.config.consolidation.display_probability {
        artefacts.retain(|a| a.kind != DISPLAY);
        events.retain(|event| !DISPLAY_EVENTS.contains(&event.kind.as_str()));
    }
    Ok(Json(LearnArtefacts { artefacts, events }))
}
