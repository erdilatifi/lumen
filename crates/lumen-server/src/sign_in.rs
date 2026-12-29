use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use axum::Router;
use axum::extract::{RawQuery, State};
use axum::http::{HeaderName, StatusCode, header};
use axum::routing::get;
use lumen_core::injection::strip_invisible;
use lumen_core::{Error, Result};
use lumen_mcp_client::{Address, Fault, Grant, Reach, Route, SignIn, SignInServer};
use lumen_store::{LOCAL_WORKSPACE, SecretRef, ToolRoute, ToolServer};
use reqwest::Url;
use tokio::net::TcpListener;
use tokio::sync::{Mutex as Turn, mpsc, oneshot};
use uuid::Uuid;

use crate::access::Caller;
use crate::engine::Engine;
use crate::secrets::{PART_GONE, Secret};
use crate::tools::{at_this_computer, listed, server_name};

const SEARCH: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(600);
const EARLY: Duration = Duration::from_secs(60);
const KEY_GONE: &str = "Lumen has no key for this tool server any more. Enter it again.";
const RECEIVED: &str = "Lumen has the answer. Close this page and go back to Lumen.";
const NOT_OURS: &str = "Lumen did not ask for this.";

pub(crate) struct Held {
    name: SecretRef,
    grant: Grant,
}

type HeldTurn = Arc<Turn<Option<Held>>>;

struct Open {
    number: Uuid,
    state: Option<SignInState>,
    _until_replaced: oneshot::Sender<()>,
}

#[derive(Default)]
pub(crate) struct SignIns {
    held: Mutex<HashMap<String, HeldTurn>>,
    open: Mutex<HashMap<String, Open>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInState {
    Waiting,
    Done(Option<&'static str>),
    Failed(String),
}

pub struct SignInStart {
    pub host: String,
    pub rights: Vec<String>,
    pub page: Option<String>,
}

pub struct OwnClient {
    pub id: String,
    pub secret: Option<Secret>,
}

pub(crate) enum WebKey {
    Nothing,
    Key(String),
    SignInNeeded,
}

fn entries<T>(all: &Mutex<T>) -> MutexGuard<'_, T> {
    all.lock().unwrap_or_else(|e| e.into_inner())
}

impl SignIns {
    pub(crate) fn held(&self, id: &str) -> HeldTurn {
        entries(&self.held).entry(id.into()).or_default().clone()
    }

    pub(crate) fn end(&self, id: &str) {
        entries(&self.open).remove(id);
    }

    fn start(&self, id: &str) -> (Uuid, oneshot::Receiver<()>) {
        let (until_replaced, replaced) = oneshot::channel();
        let open = Open {
            number: Uuid::now_v7(),
            state: None,
            _until_replaced: until_replaced,
        };
        let number = open.number;
        entries(&self.open).insert(id.into(), open);
        (number, replaced)
    }

    fn settle(&self, id: &str, number: Uuid, state: SignInState) -> bool {
        match entries(&self.open).get_mut(id) {
            Some(open) if open.number == number => {
                open.state = Some(state);
                true
            }
            _ => false,
        }
    }

    fn is_current(&self, id: &str, number: Uuid) -> bool {
        entries(&self.open)
            .get(id)
            .is_some_and(|open| open.number == number)
    }
}

fn upstream(fault: Fault) -> Error {
    match fault {
        Fault::NotSent(why) => Error::Invalid(why),
        fault => Error::Upstream(fault.to_string()),
    }
}

fn address(server: &ToolServer) -> Result<Address> {
    let (url, reach) = match &server.route {
        ToolRoute::Program { .. } => {
            return Err(Error::Invalid(
                "a program has no sign-in page; it takes its keys as named variables".into(),
            ));
        }
        ToolRoute::PublicWeb { url } => (url, Reach::Public),
        ToolRoute::LocalWeb { url } => (url, Reach::ThisComputer),
    };
    Ok(Address {
        url: url.clone(),
        token: None,
        reach,
    })
}

fn ends_soon(grant: &Grant) -> bool {
    grant
        .ends()
        .is_some_and(|ends| ends <= SystemTime::now() + EARLY)
}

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

async fn answer_to(listener: TcpListener, state: &str) -> Option<String> {
    let (answers, mut answer) = mpsc::channel(1);
    let (stop, stopped) = oneshot::channel::<()>();
    let app = Router::new()
        .route("/signed-in", get(answered))
        .with_state((Arc::from(state), answers));
    let page = axum::serve(listener, app).with_graceful_shutdown(async {
        let _ = stopped.await;
    });
    tokio::spawn(page.into_future());
    let query = answer.recv().await;
    drop(stop);
    query
}

impl Engine {
    pub(crate) async fn kept_secret(
        self: &Arc<Self>,
        server: &ToolServer,
    ) -> Result<Option<Secret>> {
        let Some(name) = server.secret_ref.clone() else {
            return Ok(None);
        };
        self.with_secrets(move |s| s.read(&name))
            .await?
            .ok_or_else(|| Error::Invalid(KEY_GONE.into()))
            .map(Some)
    }

    async fn keep_grant(
        self: &Arc<Self>,
        id: &str,
        held: &mut Option<Held>,
        grant: Grant,
    ) -> Result<Option<&'static str>> {
        let (name, notice) = self.keep_sign_in(Secret::new(grant.as_kept())?).await?;
        let name = Some(name);
        let replaced = self
            .store
            .replace_tool_server_secret(LOCAL_WORKSPACE, id, name.as_ref());
        match replaced {
            Ok(old) => {
                *held = name.map(|name| Held { name, grant });
                self.drop_key(old).await;
                Ok(notice)
            }
            Err(error) => {
                self.drop_key(name).await;
                Err(error)
            }
        }
    }

    pub(crate) async fn web_key(
        self: &Arc<Self>,
        id: &str,
        refused: Option<String>,
    ) -> Result<WebKey> {
        let turn = self.sign_ins.held(id);
        let mut held = turn.lock().await;
        let server = self.saved_server(id)?;
        let Some(name) = server.secret_ref.clone() else {
            return Ok(WebKey::Nothing);
        };
        if held.as_ref().is_none_or(|held| held.name != name) {
            let entry = match self.kept_secret(&server).await {
                Ok(Some(entry)) => entry,
                Ok(None) => return Ok(WebKey::Nothing),
                Err(Error::Invalid(gone)) if gone == PART_GONE => return Ok(WebKey::SignInNeeded),
                Err(error) => return Err(error),
            };
            let Some(grant) = Grant::from_kept(entry.expose()) else {
                return Ok(match refused {
                    Some(_) => WebKey::SignInNeeded,
                    None => WebKey::Key(entry.expose().to_owned()),
                });
            };
            *held = Some(Held { name, grant });
        }
        let Some(grant) = held.as_ref().map(|held| held.grant.clone()) else {
            return Ok(WebKey::Nothing);
        };
        let key = grant.address().token;
        if !ends_soon(&grant) && (refused.is_none() || refused != key) {
            return Ok(key.map_or(WebKey::Nothing, WebKey::Key));
        }
        let renewed = match grant.renew().await {
            Ok(renewed) => renewed,
            Err(Fault::SignInNeeded(_) | Fault::ClientUnknown) => return Ok(WebKey::SignInNeeded),
            Err(fault) => return Err(Error::Upstream(fault.to_string())),
        };
        let key = renewed.address().token;
        if let Some(held) = held.as_mut() {
            held.grant = renewed.clone();
        }
        if let Err(error) = self.keep_grant(id, &mut held, renewed).await {
            tracing::warn!(server = id, %error, "a renewed sign-in is kept only until Lumen closes");
        }
        Ok(key.map_or(WebKey::Nothing, WebKey::Key))
    }

    pub async fn begin_sign_in(
        self: &Arc<Self>,
        caller: &Caller,
        id: &str,
        own: Option<OwnClient>,
    ) -> Result<SignInStart> {
        at_this_computer(caller)?;
        self.saved_server(id)?;
        let (number, replaced) = self.sign_ins.start(id);
        let server = self.saved_server(id)?;
        let address = address(&server)?;
        let asked = listed(server_name(&server)?, Route::Web(address.clone())).await;
        let challenge = match asked {
            Err(Fault::SignInNeeded(challenge)) => challenge,
            Err(fault) => return Err(upstream(fault)),
            Ok(_) => {
                return Err(Error::Invalid(
                    "this tool server works without a sign-in".into(),
                ));
            }
        };
        let earlier = self.kept_secret(&server).await.ok().flatten();
        let earlier = earlier.and_then(|entry| Grant::from_kept(entry.expose()));
        let place = SignInServer::find(&address, &challenge, earlier.as_ref(), SEARCH)
            .await
            .map_err(upstream)?;
        let mut start = SignInStart {
            host: place.host().to_owned(),
            rights: place.scope().iter().map(|r| strip_invisible(r)).collect(),
            page: None,
        };
        if own.is_none() && !place.registers() {
            return Ok(start);
        }
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let redirect = format!("http://{}/signed-in", listener.local_addr()?);
        let client = match own {
            Some(own) => place.client(own.id, own.secret.map(|s| s.expose().to_owned())),
            None => place.register(&redirect).await,
        };
        let sign_in = place
            .begin(client.map_err(upstream)?, &redirect)
            .map_err(upstream)?;
        start.page = Some(sign_in.page().to_owned());
        if !self.sign_ins.settle(id, number, SignInState::Waiting) {
            return Err(Error::Invalid(
                "the key or the sign-in of this tool server changed meanwhile; start again".into(),
            ));
        }
        let (engine, id) = (self.clone(), id.to_owned());
        tokio::spawn(async move {
            let query = tokio::select! {
                query = answer_to(listener, sign_in.state()) => query,
                () = tokio::time::sleep(PATIENCE) => None,
                _ = replaced => return,
            };
            let state = match query {
                Some(query) => engine.finish_sign_in(&id, number, sign_in, &query).await,
                None => Err(Error::Upstream("nobody signed in within 10 minutes".into())),
            };
            let state =
                state.map_or_else(|e| SignInState::Failed(e.to_string()), SignInState::Done);
            engine.sign_ins.settle(&id, number, state);
        });
        Ok(start)
    }

    async fn finish_sign_in(
        self: &Arc<Self>,
        id: &str,
        number: Uuid,
        sign_in: SignIn,
        query: &str,
    ) -> Result<Option<&'static str>> {
        let grant = sign_in.finish(query).await.map_err(upstream)?;
        let turn = self.sign_ins.held(id);
        let mut held = turn.lock().await;
        if !self.sign_ins.is_current(id, number) {
            return Ok(None);
        }
        self.keep_grant(id, &mut held, grant).await
    }

    pub fn sign_in_state(&self, caller: &Caller, id: &str) -> Result<Option<SignInState>> {
        at_this_computer(caller)?;
        self.saved_server(id)?;
        Ok(entries(&self.sign_ins.open)
            .get(id)
            .and_then(|open| open.state.clone()))
    }
}
