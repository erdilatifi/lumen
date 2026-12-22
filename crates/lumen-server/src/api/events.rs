use std::convert::Infallible;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use axum::Extension;
use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures::stream::Stream;
use lumen_core::events::AppEvent;
use tokio::sync::broadcast::{self, Receiver, Sender, error::RecvError};

use crate::access::Caller;
use crate::engine::Engine;

const BACKLOG: usize = 256;
const HEARTBEAT: Duration = Duration::from_secs(15);

pub struct EventHub(Mutex<Option<Sender<AppEvent>>>);

impl Default for EventHub {
    fn default() -> Self {
        Self(Mutex::new(Some(broadcast::channel(BACKLOG).0)))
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
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[utoipa::path(get, path = "/v1/events",
    responses((status = 200, description = "text/event-stream of AppEvent; resync means: read the present state again", body = AppEvent, content_type = "text/event-stream")))]
pub async fn events(
    State(engine): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let receiver = engine.events.subscribe();
    Sse::new(follow(engine, caller, receiver)).keep_alive(KeepAlive::new().interval(HEARTBEAT))
}

fn follow(
    engine: Arc<Engine>,
    caller: Caller,
    mut receiver: Receiver<AppEvent>,
) -> impl Stream<Item = Result<Event, Infallible>> {
    async_stream::stream! {
        yield frame(&AppEvent::Resync);
        loop {
            let next = tokio::time::timeout(HEARTBEAT, receiver.recv()).await;
            if !engine.still_admits(&caller) {
                break;
            }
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
        AppEvent::Job { collection_id, .. } => engine.sees(caller, collection_id.as_deref()),
    }
}

fn frame(event: &AppEvent) -> Result<Event, Infallible> {
    Ok(Event::default()
        .event(event.name())
        .data(serde_json::to_string(event).unwrap_or_default()))
}
