use std::path::Path;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use lumen_llm::signin::openai::{
    Endpoints, Failure, OFFERED, Pending, SignIn, Tokens, callback_query,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const ISSUER: &str = "https://auth.openai.com";
const HOST_ID: &str = "urn:uuid:4f9c0f5e-1111-4222-8333-944444444444";
const ALL_SCOPES: &str = "openid offline_access resource.invoke chatgpt.tokens.use.direct";

type Seen = Arc<Mutex<Vec<(String, String)>>>;
type Replies = Arc<Mutex<Vec<(u16, Value)>>>;

struct Stub {
    sign_in: SignIn,
    seen: Seen,
    replies: Replies,
}

impl Stub {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (seen, replies) = (Seen::default(), Replies::default());
        let (kept, next) = (seen.clone(), replies.clone());
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let request = read_request(&mut socket).await;
                kept.lock().unwrap().push(request);
                let (status, body) = next.lock().unwrap().remove(0);
                let body = body.to_string();
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        let sign_in = SignIn::new(Endpoints {
            token: format!("{base}/token"),
            revoke: format!("{base}/revoke"),
            ..Endpoints::default()
        })
        .unwrap();
        Self {
            sign_in,
            seen,
            replies,
        }
    }

    fn answers(&self, status: u16, body: Value) {
        self.replies.lock().unwrap().push((status, body));
    }

    fn sent(&self, index: usize) -> (String, Vec<(String, String)>) {
        let (path, body) = self.seen.lock().unwrap()[index].clone();
        (path, pairs(&body))
    }
}

async fn read_request(socket: &mut TcpStream) -> (String, String) {
    let mut bytes = Vec::new();
    let mut part = [0u8; 4096];
    loop {
        let read = socket.read(&mut part).await.unwrap();
        bytes.extend_from_slice(&part[..read]);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head
                .lines()
                .find_map(|line| {
                    line.to_lowercase()
                        .strip_prefix("content-length:")
                        .map(str::to_owned)
                })
                .map_or(0, |value| value.trim().parse().unwrap());
            if body.len() >= length {
                let path = head.split_whitespace().nth(1).unwrap().to_owned();
                return (path, body.to_owned());
            }
        }
        assert!(read > 0, "the request ended early");
    }
}

fn pairs(query: &str) -> Vec<(String, String)> {
    url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect()
}

fn value<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn asked(pending: &Pending) -> Vec<(String, String)> {
    pairs(pending.url.split_once('?').unwrap().1)
}

fn identity(client_id: &str, nonce: &str) -> String {
    let claims = json!({"iss": ISSUER, "aud": client_id, "nonce": nonce, "exp": 5_000, "sub": "s"});
    format!("h.{}.s", URL_SAFE_NO_PAD.encode(claims.to_string()))
}

fn granted(client_id: &str, nonce: &str, scope: &str) -> Value {
    json!({
        "access_token": "access-1",
        "refresh_token": "refresh-1",
        "id_token": identity(client_id, nonce),
        "expires_in": 3600,
        "scope": scope,
    })
}

fn state_and_nonce(pending: &Pending) -> (String, String) {
    let sent = asked(pending);
    (
        value(&sent, "state").unwrap().into(),
        value(&sent, "nonce").unwrap().into(),
    )
}

async fn signed_in(stub: &Stub) -> Tokens {
    let pending = stub.sign_in.begin(HOST_ID, None, 1455).unwrap();
    let (state, nonce) = state_and_nonce(&pending);
    stub.answers(200, granted("oaiapp_1", &nonce, ALL_SCOPES));
    let query = format!("code=c1&state={state}&client_id=oaiapp_1&iss={ISSUER}");
    stub.sign_in.finish(pending, &query, 1_000).await.unwrap()
}

#[tokio::test]
async fn a_first_sign_in_registers_and_proves_it_asked() {
    let stub = Stub::start().await;
    let pending = stub.sign_in.begin(HOST_ID, None, 1455).unwrap();
    let sent = asked(&pending);
    for (name, expected) in [
        ("client_id", "dynamic_agent_client"),
        ("agent_name_hint", "Lumen"),
        ("ext_agent_host_id", HOST_ID),
        ("redirect_uri", "http://127.0.0.1:1455/auth/callback"),
        ("resource", "https://api.openai.com/v1"),
        ("code_challenge_method", "S256"),
    ] {
        assert_eq!(value(&sent, name), Some(expected), "{name}");
    }
    let challenge = value(&sent, "code_challenge").unwrap().to_owned();
    let (state, nonce) = state_and_nonce(&pending);
    stub.answers(200, granted("oaiapp_1", &nonce, ALL_SCOPES));
    let tokens = stub
        .sign_in
        .finish(
            pending,
            &format!("code=c1&state={state}&client_id=oaiapp_1"),
            1_000,
        )
        .await
        .unwrap();
    assert_eq!(tokens.client_id, "oaiapp_1");
    assert_eq!(tokens.access.as_str(), "access-1");
    assert_eq!(tokens.expires_at, 4_600);
    assert!(tokens.plan_usage);
    let (path, exchange) = stub.sent(0);
    assert_eq!(path, "/token");
    assert_eq!(value(&exchange, "client_id"), Some("oaiapp_1"));
    let verifier = value(&exchange, "code_verifier").unwrap();
    assert_eq!(URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)), challenge);
}

#[tokio::test]
async fn a_later_sign_in_keeps_its_client_and_notices_missing_plan_usage() {
    let stub = Stub::start().await;
    let pending = stub.sign_in.begin(HOST_ID, Some("oaiapp_1"), 1455).unwrap();
    assert_eq!(value(&asked(&pending), "client_id"), Some("oaiapp_1"));
    assert_eq!(value(&asked(&pending), "agent_name_hint"), None);
    let (state, nonce) = state_and_nonce(&pending);
    stub.answers(200, granted("oaiapp_1", &nonce, "openid offline_access"));
    let tokens = stub
        .sign_in
        .finish(pending, &format!("code=c1&state={state}"), 1_000)
        .await
        .unwrap();
    assert!(!tokens.plan_usage);
}

#[tokio::test]
async fn a_declined_or_foreign_answer_never_reaches_the_token_address() {
    let stub = Stub::start().await;
    let answers: [fn(&str) -> String; 5] = [
        |state| format!("error=access_denied&state={state}"),
        |_| "code=c1&state=other&client_id=oaiapp_1".into(),
        |state| format!("code=c1&state={state}&client_id=oaiapp_1&iss=https://other.example"),
        |state| format!("code=c1&state={state}"),
        |state| format!("code=c1&state={state}&client_id=dynamic_agent_client"),
    ];
    for (index, answer) in answers.into_iter().enumerate() {
        let pending = stub.sign_in.begin(HOST_ID, None, 1455).unwrap();
        let (state, _) = state_and_nonce(&pending);
        let failure = stub
            .sign_in
            .finish(pending, &answer(&state), 1_000)
            .await
            .err()
            .unwrap();
        assert_eq!(matches!(failure, Failure::Denied), index == 0, "{index}");
    }
    assert!(stub.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_identity_for_another_attempt_is_refused() {
    let stub = Stub::start().await;
    let pending = stub.sign_in.begin(HOST_ID, None, 1455).unwrap();
    let (state, _) = state_and_nonce(&pending);
    stub.answers(200, granted("oaiapp_1", "another nonce", ALL_SCOPES));
    let failure = stub
        .sign_in
        .finish(
            pending,
            &format!("code=c1&state={state}&client_id=oaiapp_1"),
            1_000,
        )
        .await
        .err()
        .unwrap();
    assert!(matches!(failure, Failure::Refused(_)));
}

#[tokio::test]
async fn an_access_token_is_renewed_only_near_its_end_and_the_refresh_token_rotates() {
    let stub = Stub::start().await;
    let mut tokens = signed_in(&stub).await;
    stub.sign_in.renew(&mut tokens, 2_000).await.unwrap();
    assert_eq!(stub.seen.lock().unwrap().len(), 1);
    stub.answers(
        200,
        json!({"access_token": "access-2", "refresh_token": "refresh-2", "expires_in": 3600}),
    );
    stub.sign_in.renew(&mut tokens, 4_590).await.unwrap();
    let (_, renewal) = stub.sent(1);
    assert_eq!(value(&renewal, "grant_type"), Some("refresh_token"));
    assert_eq!(value(&renewal, "refresh_token"), Some("refresh-1"));
    assert_eq!(value(&renewal, "client_id"), Some("oaiapp_1"));
    assert_eq!(tokens.refresh.as_str(), "refresh-2");
    assert_eq!(tokens.expires_at, 8_190);
    assert!(tokens.plan_usage);
}

#[tokio::test]
async fn an_ended_login_is_told_apart_from_a_server_that_is_down() {
    let stub = Stub::start().await;
    let mut tokens = signed_in(&stub).await;
    for body in [
        json!({"error": "invalid_grant"}),
        json!({"error": {"code": "refresh_token_reused"}}),
    ] {
        stub.answers(400, body);
        let failure = stub.sign_in.renew(&mut tokens, 9_000).await.unwrap_err();
        assert!(matches!(failure, Failure::Expired));
    }
    stub.answers(503, json!({}));
    let failure = stub.sign_in.renew(&mut tokens, 9_000).await.unwrap_err();
    assert!(matches!(failure, Failure::Unreachable(_)));
    assert_eq!(tokens.refresh.as_str(), "refresh-1");
}

#[tokio::test]
async fn signing_out_revokes_the_refresh_token_and_says_when_it_could_not() {
    let stub = Stub::start().await;
    let tokens = signed_in(&stub).await;
    stub.answers(200, json!({}));
    stub.sign_in.sign_out(&tokens).await.unwrap();
    let (path, revocation) = stub.sent(1);
    assert_eq!(path, "/revoke");
    assert_eq!(value(&revocation, "token"), Some("refresh-1"));
    assert_eq!(value(&revocation, "client_id"), Some("oaiapp_1"));
    stub.answers(503, json!({}));
    assert!(stub.sign_in.sign_out(&tokens).await.is_err());
}

#[tokio::test]
async fn the_listener_answers_only_the_callback_path() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let waiting = tokio::spawn(async move { callback_query(&listener).await.unwrap() });
    for (path, status) in [
        ("/favicon.ico", "404"),
        ("/auth/callback?code=c1&state=s", "200"),
    ] {
        let mut socket = TcpStream::connect(address).await.unwrap();
        let request = format!("GET {path} HTTP/1.1\r\nhost: x\r\n\r\n");
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).await.unwrap();
        assert!(reply.starts_with(&format!("HTTP/1.1 {status}")), "{reply}");
    }
    assert_eq!(waiting.await.unwrap(), "code=c1&state=s");
}

#[test]
fn the_sign_in_is_offered_only_with_a_saved_confirmation() {
    let saved = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/confirmations/chatgpt.md");
    assert!(!OFFERED || saved.is_file());
}
