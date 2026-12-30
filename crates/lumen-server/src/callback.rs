use std::sync::Arc;

use axum::Router;
use axum::extract::{RawQuery, State};
use axum::http::{HeaderName, StatusCode, header};
use axum::routing::get;
use reqwest::Url;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};

const RECEIVED: &str = "Lumen has the answer. Close this page and go back to Lumen.";
const NOT_OURS: &str = "Lumen did not ask for this.";

type Answers = (Arc<str>, mpsc::Sender<String>);
type Page = (StatusCode, [(HeaderName, &'static str); 2], &'static str);

async fn answered(State((state, answers)): State<Answers>, RawQuery(query): RawQuery) -> Page {
    let query = query.unwrap_or_default();
    let ours = Url::parse(&format!("http://localhost/?{query}"))
        .is_ok_and(|url| url.query_pairs().any(|(k, v)| k == "state" && v == *state));
    let (status, said) = match ours && answers.try_send(query).is_ok() {
        true => (StatusCode::OK, RECEIVED),
        false => (StatusCode::BAD_REQUEST, NOT_OURS),
    };
    let headers = [
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
    ];
    (status, headers, said)
}

pub async fn answer_to(listener: TcpListener, path: &str, state: &str) -> Option<String> {
    let (answers, mut answer) = mpsc::channel(1);
    let (stop, stopped) = oneshot::channel::<()>();
    let app = Router::new()
        .route(path, get(answered))
        .with_state((Arc::from(state), answers));
    let page = axum::serve(listener, app).with_graceful_shutdown(async {
        let _ = stopped.await;
    });
    tokio::spawn(page.into_future());
    let query = answer.recv().await;
    drop(stop);
    query
}
