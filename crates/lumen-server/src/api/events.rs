use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use axum::Extension;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use futures::stream::Stream;
use lumen_core::events::AppEvent;
use lumen_store::LOCAL_WORKSPACE;
use tokio::sync::broadcast::{self, Receiver, Sender, error::RecvError};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::access::Caller;
use crate::api::error::ApiError;
use crate::engine::Engine;

const BACKLOG: usize = 256;
const HEARTBEAT: Duration = Duration::from_secs(15);
const STREAMS_PER_CALLER: usize = 32;

pub struct EventHub {
    sender: Mutex<Option<Sender<AppEvent>>>,
    seats: Mutex<HashMap<String, Arc<Semaphore>>>,
}

impl Default for EventHub {
    fn default() -> Self {
        Self {
            sender: Mutex::new(Some(broadcast::channel(BACKLOG).0)),
            seats: Default::default(),
        }
    }
}

impl EventHub {
    pub fn publish(&self, event: AppEvent) {
        if let Some(sender) = self.sender().as_ref() {
            let _ = sender.send(event);
        }
    }

    pub fn listeners(&self) -> usize {
        self.sender().as_ref().map_or(0, Sender::receiver_count)
    }

    pub fn close(&self) {
        self.sender().take();
    }

    fn subscribe(&self) -> Receiver<AppEvent> {
        match self.sender().as_ref() {
            Some(sender) => sender.subscribe(),
            None => broadcast::channel(1).1,
        }
    }

    fn sender(&self) -> MutexGuard<'_, Option<Sender<AppEvent>>> {
        self.sender.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn seat(&self, principal: String) -> Option<OwnedSemaphorePermit> {
        self.seats
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(principal)
            .or_insert_with(|| Arc::new(Semaphore::new(STREAMS_PER_CALLER)))
            .clone()
            .try_acquire_owned()
            .ok()
    }
}

fn from_another_site(headers: &HeaderMap) -> bool {
    headers
        .get("sec-fetch-site")
        .is_some_and(|site| site != "same-origin" && site != "none")
}

#[utoipa::path(get, path = "/v1/events",
    responses(
        (status = 200, description = "text/event-stream of AppEvent; resync means: read the present state again", body = AppEvent, content_type = "text/event-stream"),
        (status = 403, description = "a page of another site asked for the stream"),
        (status = 429, description = "this key already holds its limit of open streams")
    ))]
pub async fn events(
    State(engine): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
    headers: HeaderMap,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, ApiError> {
    if from_another_site(&headers) {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "cross-origin requests are refused",
        ));
    }
    let seat = engine.events.seat(caller.principal()).ok_or_else(|| {
        ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too many open event streams; close one first",
        )
    })?;
    let receiver = engine.events.subscribe();
    Ok(Sse::new(follow(engine, caller, receiver, seat))
        .keep_alive(KeepAlive::new().interval(HEARTBEAT)))
}

fn follow(
    engine: Arc<Engine>,
    caller: Caller,
    mut receiver: Receiver<AppEvent>,
    seat: OwnedSemaphorePermit,
) -> impl Stream<Item = Result<Event, Infallible>> {
    async_stream::stream! {
        let _seat = seat;
        yield frame(&AppEvent::Resync);
        loop {
            let next = tokio::time::timeout(HEARTBEAT, receiver.recv()).await;
            let Some(caller) = engine.current(&caller) else {
                break;
            };
            match next {
                Ok(Ok(event)) if shows(&engine, &caller, &event) => yield frame(&event),
                Ok(Err(RecvError::Lagged(_))) => {
                    receiver = receiver.resubscribe();
                    yield frame(&AppEvent::Resync);
                }
                Ok(Err(RecvError::Closed)) => break,
                Ok(Ok(_)) | Err(_) => {}
            }
        }
    }
}

fn shows(engine: &Engine, caller: &Caller, event: &AppEvent) -> bool {
    match event {
        AppEvent::Resync => true,
        AppEvent::AgentTask { task_id } => engine
            .store
            .agent_task(LOCAL_WORKSPACE, task_id)
            .ok()
            .flatten()
            .is_some_and(|task| caller.owns(&task.created_by)),
        AppEvent::Job { collection_id, .. } | AppEvent::Answer { collection_id, .. } => {
            engine.sees(caller, collection_id.as_deref())
        }
    }
}

fn frame(event: &AppEvent) -> Result<Event, Infallible> {
    Ok(Event::default()
        .event(event.name())
        .data(serde_json::to_string(event).unwrap_or_default()))
}
