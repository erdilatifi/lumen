use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::http::StatusCode;
use axum::routing::post;
use lumen_core::{Error, Result};
use lumen_llm::signin::openai::{CALLBACK_PATH, Endpoints, Failure, SignIn, Tokens};
use lumen_server::callback::answer_to;
use lumen_server::secrets::{MemorySecrets, Secret, SecretPlace, SecretStore, Secrets};
use lumen_server::signin::{PlanSignIn, keep, kept};
use lumen_store::SecretRef;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

const KEPT: &str = r#"{"client_id":"c","refresh":"first","plan_usage":true}"#;

#[derive(Default)]
struct OpenAi {
    renewals: AtomicUsize,
    revoked: Mutex<Vec<String>>,
}

async fn stub(openai: &Arc<OpenAi>, revoke: StatusCode) -> SignIn {
    let (renewing, revoking) = (openai.clone(), openai.clone());
    let app = Router::new()
        .route(
            "/token",
            post(move || async move {
                let count = renewing.renewals.fetch_add(1, Ordering::SeqCst) + 1;
                tokio::time::sleep(Duration::from_millis(200)).await;
                json!({
                    "access_token": format!("access-{count}"),
                    "refresh_token": format!("refresh-{count}"),
                    "expires_in": 3600,
                })
                .to_string()
            }),
        )
        .route(
            "/revoke",
            post(move |body: String| async move {
                revoking.revoked.lock().unwrap().push(body);
                revoke
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    SignIn::new(Endpoints {
        token: format!("{base}/token"),
        revoke: format!("{base}/revoke"),
        ..Endpoints::default()
    })
    .unwrap()
}

#[derive(Clone, Default)]
struct Keychain {
    entries: Arc<MemorySecrets>,
    refuses: Arc<AtomicBool>,
    names: Arc<Mutex<Vec<SecretRef>>>,
}

impl Keychain {
    fn held(&self) -> usize {
        let names = self.names.lock().unwrap();
        let held = |name: &&SecretRef| self.entries.read(name).unwrap().is_some();
        names.iter().filter(held).count()
    }
}

impl SecretStore for Keychain {
    fn save(&self, name: &SecretRef, secret: &Secret) -> Result<()> {
        if self.refuses.load(Ordering::SeqCst) {
            return Err(Error::Storage("locked".into()));
        }
        if secret.expose().len() > 2500 {
            return Err(Error::Invalid("too long for this keychain".into()));
        }
        let mut names = self.names.lock().unwrap();
        if !names.contains(name) {
            names.push(name.clone());
        }
        self.entries.save(name, secret)
    }

    fn read(&self, name: &SecretRef) -> Result<Option<Secret>> {
        self.entries.read(name)
    }

    fn remove(&self, name: &SecretRef) -> Result<bool> {
        self.entries.remove(name)
    }
}

struct SignedIn {
    openai: Arc<OpenAi>,
    secrets: Arc<Secrets>,
    name: SecretRef,
    plan: Arc<PlanSignIn>,
}

async fn signed_in_with(secrets: Secrets, revoke: StatusCode) -> SignedIn {
    let openai = Arc::default();
    let sign_in = stub(&openai, revoke).await;
    let secrets = Arc::new(secrets);
    let name = keep(&secrets, &Tokens::from_kept(KEPT).unwrap()).unwrap().0;
    let plan = PlanSignIn::new(sign_in, secrets.clone(), name.clone());
    SignedIn {
        openai,
        secrets,
        name,
        plan,
    }
}

async fn signed_in() -> SignedIn {
    signed_in_with(Secrets::in_memory(), StatusCode::OK).await
}

fn gone(secrets: &Secrets, name: &SecretRef) -> bool {
    !matches!(secrets.read(name), Ok(Some(_)))
}

fn refresh(secrets: &Secrets, name: &SecretRef) -> Option<String> {
    kept(secrets, name)
        .unwrap()
        .map(|held| held.refresh.to_string())
}

#[tokio::test]
async fn requests_at_the_same_time_renew_once_and_keep_the_new_token_under_the_same_name() {
    let it = signed_in().await;
    let (one, two) = tokio::join!(it.plan.access(100), it.plan.access(100));
    assert_eq!(one.unwrap().unwrap().as_str(), "access-1");
    assert_eq!(two.unwrap().unwrap().as_str(), "access-1");
    assert_eq!(
        it.plan.access(200).await.unwrap().unwrap().as_str(),
        "access-1"
    );
    assert_eq!(it.openai.renewals.load(Ordering::SeqCst), 1);
    assert_eq!(refresh(&it.secrets, &it.name).unwrap(), "refresh-1");
    assert_eq!(
        it.plan.access(3_650).await.unwrap().unwrap().as_str(),
        "access-2"
    );
    assert_eq!(refresh(&it.secrets, &it.name).unwrap(), "refresh-2");
}

#[tokio::test]
async fn a_caller_that_gives_up_does_not_lose_the_renewed_token() {
    let it = signed_in().await;
    let waited = tokio::time::timeout(Duration::from_millis(50), it.plan.access(100)).await;
    assert!(waited.is_err());
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(refresh(&it.secrets, &it.name).unwrap(), "refresh-1");
}

#[tokio::test]
async fn a_keychain_that_refuses_a_renewal_does_not_lose_the_sign_in() {
    let keychain = Keychain::default();
    let secrets = Secrets::with_keychain(Box::new(keychain.clone()));
    let it = signed_in_with(secrets, StatusCode::OK).await;
    keychain.refuses.store(true, Ordering::SeqCst);
    it.plan.access(100).await.unwrap().unwrap();
    assert_eq!(refresh(&it.secrets, &it.name).unwrap(), "refresh-1");
    keychain.refuses.store(false, Ordering::SeqCst);
    it.plan.access(3_650).await.unwrap().unwrap();
    let saved = keychain.entries.read(&it.name).unwrap().unwrap();
    assert!(saved.expose().contains("refresh-2"));
    assert_eq!(refresh(&it.secrets, &it.name).unwrap(), "refresh-2");
}

#[tokio::test]
async fn a_long_sign_in_stays_in_the_keychain_and_leaves_no_parts_behind() {
    let keychain = Keychain::default();
    let secrets = Arc::new(Secrets::with_keychain(Box::new(keychain.clone())));
    let long = KEPT.replace("first", &"x".repeat(6000));
    let (name, place) = keep(&secrets, &Tokens::from_kept(&long).unwrap()).unwrap();
    assert_eq!(place, SecretPlace::Keychain);
    assert!(keychain.held() > 1);
    let sign_in = stub(&Arc::default(), StatusCode::OK).await;
    let plan = PlanSignIn::new(sign_in, secrets.clone(), name.clone());
    plan.access(100).await.unwrap().unwrap();
    assert_eq!(refresh(&secrets, &name).unwrap(), "refresh-1");
    assert_eq!(keychain.held(), 1);
    plan.sign_out().await.unwrap().unwrap();
    assert_eq!(keychain.held(), 0);
}

#[tokio::test]
async fn signing_out_after_a_keychain_fallback_leaves_nothing_behind() {
    let keychain = Keychain::default();
    let secrets = Secrets::with_keychain(Box::new(keychain.clone()));
    let it = signed_in_with(secrets, StatusCode::OK).await;
    keychain.refuses.store(true, Ordering::SeqCst);
    it.plan.access(100).await.unwrap().unwrap();
    it.plan.sign_out().await.unwrap().unwrap();
    assert!(keychain.entries.read(&it.name).unwrap().is_none());
    assert!(gone(&it.secrets, &it.name));
}

#[tokio::test]
async fn signing_out_removes_the_kept_sign_in_even_when_revoking_fails() {
    for status in [StatusCode::OK, StatusCode::INTERNAL_SERVER_ERROR] {
        let it = signed_in_with(Secrets::in_memory(), status).await;
        let revoked = it.plan.sign_out().await.unwrap();
        assert_eq!(revoked.is_ok(), status.is_success());
        assert!(gone(&it.secrets, &it.name));
    }
}

#[tokio::test]
async fn signing_out_removes_a_damaged_entry_and_says_it_was_not_revoked() {
    let it = signed_in().await;
    let damaged = Secret::new("not a sign-in").unwrap();
    assert_eq!(
        it.secrets.replace(&it.name, &damaged).unwrap(),
        SecretPlace::UntilClosed
    );
    let revoked = it.plan.sign_out().await.unwrap();
    assert!(matches!(revoked, Err(Failure::NotRevoked)));
    assert!(gone(&it.secrets, &it.name));
}

#[tokio::test]
async fn signing_out_during_a_renewal_revokes_the_newest_token_and_nothing_comes_back() {
    let it = signed_in().await;
    let (renewed, out) = tokio::join!(it.plan.access(100), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        it.plan.sign_out().await
    });
    renewed.unwrap().unwrap();
    out.unwrap().unwrap();
    assert!(it.openai.revoked.lock().unwrap()[0].contains("token=refresh-1"));
    assert!(gone(&it.secrets, &it.name));
    let later = it.plan.access(100).await.unwrap();
    assert!(matches!(later, Err(Failure::Expired)));
}

async fn replied(address: SocketAddr, path: &str) -> String {
    let mut socket = TcpStream::connect(address).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n");
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut reply = String::new();
    socket.read_to_string(&mut reply).await.unwrap();
    reply
}

async fn waiting_for_the_callback() -> (SocketAddr, JoinHandle<Option<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let waiting = tokio::spawn(async move { answer_to(listener, CALLBACK_PATH, "s1").await });
    (address, waiting)
}

#[tokio::test]
async fn the_callback_page_ends_only_on_the_answer_to_its_own_attempt() {
    let (address, waiting) = waiting_for_the_callback().await;
    for (path, status) in [
        ("/favicon.ico", "404"),
        ("/auth/callback?code=c1", "400"),
        ("/auth/callback?code=c1&state=other", "400"),
        ("/auth/callback?error=access_denied&state=", "400"),
    ] {
        let reply = replied(address, path).await;
        assert!(reply.starts_with(&format!("HTTP/1.1 {status}")), "{reply}");
    }
    let reply = replied(address, "/auth/callback?code=c1&state=s1").await;
    assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
    assert_eq!(waiting.await.unwrap().unwrap(), "code=c1&state=s1");
}

#[tokio::test]
async fn an_idle_connection_does_not_hold_up_the_callback() {
    let (address, waiting) = waiting_for_the_callback().await;
    let idle = TcpStream::connect(address).await.unwrap();
    let asked = replied(address, "/auth/callback?code=c1&state=s1");
    let reply = tokio::time::timeout(Duration::from_secs(5), asked)
        .await
        .expect("the callback waited behind an idle connection");
    assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
    assert_eq!(waiting.await.unwrap().unwrap(), "code=c1&state=s1");
    drop(idle);
}
