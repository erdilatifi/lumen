use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use lumen_core::net::is_public;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue};
use reqwest::{Client, ClientBuilder, RequestBuilder, Response, StatusCode};
use serde_json::Value;
use tokio::time::timeout;
use url::Url;

use crate::challenge::challenge;
use crate::events::Events;
use crate::fault::Fault;
use crate::protocol::{self, Reply, Request};

const SESSION: &str = "mcp-session-id";
const CLOSE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Public,
    ThisComputer,
}

#[derive(Clone)]
pub struct Address {
    pub url: String,
    pub token: Option<String>,
    pub reach: Reach,
}

pub struct Web {
    client: Client,
    url: Url,
    next: AtomicU64,
    session: Mutex<Option<HeaderValue>>,
    max: usize,
}

impl Web {
    pub async fn open(address: &Address, max: usize, limit: Duration) -> Result<Self, Fault> {
        let (client, url) = reach(&address.url, address.reach, limit).await?;
        let mut headers = HeaderMap::new();
        if let Some(token) = &address.token {
            let mut value = HeaderValue::from_str(&format!("Bearer {token}"))
                .map_err(|_| Fault::NotSent("the key has characters that cannot be sent".into()))?;
            value.set_sensitive(true);
            headers.insert(AUTHORIZATION, value);
        }
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/json, text/event-stream"),
        );
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        let client = client
            .default_headers(headers)
            .build()
            .map_err(|e| Fault::NotSent(e.to_string()))?;
        Ok(Self {
            client,
            url,
            next: AtomicU64::new(1),
            session: Mutex::new(None),
            max,
        })
    }

    pub async fn request(&self, request: &Request, limit: Duration) -> Result<Reply, Fault> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let body = protocol::request(id, request.method, &request.params);
        if body.len() > self.max {
            return Err(Fault::NotSent("the request is too large".into()));
        }
        let exchange = async {
            let response = self.send(body, &request.headers).await?;
            if request.method == "initialize" {
                *self.session() = response.headers().get(SESSION).cloned();
            }
            self.read(response, id).await
        };
        timeout(limit, exchange)
            .await
            .unwrap_or_else(|_| Err(Fault::Unknown("it did not answer in time".into())))
    }

    pub async fn notify(
        &self,
        method: &str,
        params: Value,
        headers: &[(String, String)],
        limit: Duration,
    ) -> Result<(), Fault> {
        let sent = self.send(protocol::notification(method, params), headers);
        let response = timeout(limit, sent)
            .await
            .map_err(|_| Fault::Unknown("it did not answer in time".into()))??;
        if let Some(challenge) = challenge(&response) {
            return Err(Fault::SignInNeeded(challenge));
        }
        match response.status() {
            status if status.is_success() => Ok(()),
            status => Err(Fault::Refused(status.to_string())),
        }
    }

    pub async fn close(self) {
        let session = self.session().take();
        if let Some(session) = session {
            let end = self.client.delete(self.url.clone());
            let _ = timeout(CLOSE, end.header(SESSION, session).send()).await;
        }
    }

    fn session(&self) -> std::sync::MutexGuard<'_, Option<HeaderValue>> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn send(&self, body: String, headers: &[(String, String)]) -> Result<Response, Fault> {
        let mut post: RequestBuilder = self.client.post(self.url.clone()).body(body);
        for (name, value) in headers {
            post = post.header(name, value);
        }
        if let Some(session) = self.session().clone() {
            post = post.header(SESSION, session);
        }
        post.send().await.map_err(unsent)
    }

    async fn read(&self, response: Response, id: u64) -> Result<Reply, Fault> {
        let status = response.status();
        if let Some(challenge) = challenge(&response) {
            return Err(Fault::SignInNeeded(challenge));
        }
        if status == StatusCode::NOT_FOUND && self.session().take().is_some() {
            return Err(Fault::NotSent("the session ended, connect again".into()));
        }
        if status.is_success() && kind(&response) == "text/event-stream" {
            return self.follow(response, id).await;
        }
        let body = body(response, self.max).await;
        if status.is_success() {
            return answer(&body?, id).ok_or_else(not_understood);
        }
        if let Some(Err(error)) = body.ok().and_then(|body| failure(&body)) {
            return Ok(Err(error));
        }
        Err(if status.is_server_error() {
            Fault::Unknown(status.to_string())
        } else {
            Fault::Refused(status.to_string())
        })
    }

    async fn follow(&self, mut response: Response, id: u64) -> Result<Reply, Fault> {
        let mut events = Events::default();
        let mut left = self.max;
        while let Some(chunk) = response.chunk().await.map_err(broken)? {
            left = left.checked_sub(chunk.len()).ok_or_else(too_large)?;
            if let Some(reply) = events.push(&chunk).iter().find_map(|e| answer(e, id)) {
                return Ok(reply);
            }
        }
        Err(Fault::Unknown("it ended without an answer".into()))
    }
}

pub(crate) async fn reach(
    address: &str,
    reach: Reach,
    limit: Duration,
) -> Result<(ClientBuilder, Url), Fault> {
    let url = checked(address, reach)?;
    let host = url.host_str().unwrap_or_default().to_owned();
    let port = url.port_or_known_default().unwrap_or(443);
    let bare = host.trim_matches(['[', ']']);
    let found = timeout(limit, tokio::net::lookup_host((bare, port)))
        .await
        .map_err(|_| Fault::NotSent(format!("{host} was not found in time")))?
        .map_err(|e| Fault::NotSent(format!("{host} was not found: {e}")))?;
    let addresses: Vec<SocketAddr> = found.collect();
    let allowed = |found: &SocketAddr| match reach {
        Reach::Public => is_public(found.ip()),
        Reach::ThisComputer => found.ip().to_canonical().is_loopback(),
    };
    if addresses.is_empty() || !addresses.iter().all(allowed) {
        return Err(Fault::NotSent(format!(
            "{host} is not where the server is allowed to be"
        )));
    }
    let client = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(&host, &addresses)
        .user_agent("lumen");
    Ok((client, url))
}

pub(crate) async fn body(mut response: Response, max: usize) -> Result<Vec<u8>, Fault> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(broken)? {
        if chunk.len() > max - body.len() {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub(crate) fn checked(address: &str, reach: Reach) -> Result<Url, Fault> {
    let refused = |why: &str| Err(Fault::NotSent(why.into()));
    let Ok(mut url) = Url::parse(address) else {
        return refused("the address is not a web address");
    };
    if !url.username().is_empty() || url.password().is_some() {
        return refused("the address holds a name or password");
    }
    match (url.scheme(), reach) {
        ("https", _) | ("http", Reach::ThisComputer) => {}
        _ => return refused("the address must start with https"),
    }
    url.set_fragment(None);
    Ok(url)
}

fn kind(response: &Response) -> String {
    response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

fn answer(text: &[u8], id: u64) -> Option<Reply> {
    let mut message: Value = serde_json::from_slice(text).ok()?;
    if message.get("id").and_then(Value::as_u64) != Some(id) {
        return None;
    }
    protocol::reply(&mut message)
}

fn failure(text: &[u8]) -> Option<Reply> {
    let mut message: Value = serde_json::from_slice(text).ok()?;
    protocol::reply(&mut message).filter(Result::is_err)
}

fn cause(e: reqwest::Error) -> String {
    let e = e.without_url();
    let causes = std::iter::successors(std::error::Error::source(&e), |e| e.source());
    causes.fold(e.to_string(), |text, cause| format!("{text}: {cause}"))
}

pub(crate) fn unsent(e: reqwest::Error) -> Fault {
    if e.is_connect() || e.is_builder() {
        Fault::NotSent(cause(e))
    } else {
        broken(e)
    }
}

fn broken(e: reqwest::Error) -> Fault {
    Fault::Unknown(cause(e))
}

fn too_large() -> Fault {
    Fault::Unknown("its answer is too large".into())
}

fn not_understood() -> Fault {
    Fault::Unknown("its answer was not understood".into())
}
