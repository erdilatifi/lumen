use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use lumen_mcp_client::{Address, Challenge, Fault, Grant, Reach, SignIn, SignInServer};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;
use url::form_urlencoded::{Serializer, parse};

const REDIRECT: &str = "http://127.0.0.1:7171/signed-in";

const LIMIT: Duration = Duration::from_secs(30);

type Seen = Arc<Mutex<Vec<(String, HeaderMap, String)>>>;

#[derive(Clone)]
struct Server {
    role: &'static str,
    own: String,
    seen: Seen,
}

async fn handle(
    State(server): State<Server>,
    uri: Uri,
    headers: HeaderMap,
    body: String,
) -> Response {
    let (role, own) = (server.role, &server.own);
    let path = uri.path().to_owned();
    let form: HashMap<String, String> = parse(body.as_bytes()).into_owned().collect();
    server
        .seen
        .lock()
        .unwrap()
        .push((path.clone(), headers, body));
    if role == "slow" {
        tokio::time::sleep(Duration::from_millis(400)).await;
        return StatusCode::NOT_FOUND.into_response();
    }
    let reply = match path.as_str() {
        "/.well-known/oauth-protected-resource/mcp" if role == "described elsewhere" => {
            return StatusCode::NOT_FOUND.into_response();
        }
        "/described" => json!({
            "resource": format!("{own}/mcp"),
            "authorization_servers": [format!("{own}/tenant")],
        }),
        "/.well-known/oauth-protected-resource/mcp" if role != "at the root" => json!({
            "resource": match role {
                "other resource" => "https://bank.example/mcp".to_owned(),
                "resource beside" => format!("{own}/mc"),
                _ => format!("{own}/mcp"),
            },
            "authorization_servers": [match role {
                "borrowed name" => own.replace("//", "//accounts.example@") + "/tenant",
                "borrowed name with a key" => own.replace("//", "//accounts.example:x@") + "/tenant",
                "issuer with a query" => format!("{own}/tenant?a"),
                "issuer with a fragment" => format!("{own}/tenant#a"),
                _ => format!("{own}/tenant"),
            }],
            "scopes_supported": ["files:read"],
            "padding": if role == "very long" { " ".repeat(300 * 1024) } else { String::new() },
        }),
        "/.well-known/oauth-protected-resource" if role == "at the root" => json!({
            "resource": own,
            "authorization_servers": [format!("{own}/tenant")],
        }),
        "/tenant/.well-known/openid-configuration" => {
            let mut rules = json!({
                "issuer": format!("{own}/tenant"),
                "authorization_endpoint": format!("{own}/page?theme=dark"),
                "token_endpoint": format!("{own}/token"),
                "registration_endpoint": format!("{own}/register"),
                "code_challenge_methods_supported": ["plain", "S256"],
                "scopes_supported": ["files:read", "offline_access"],
                "token_endpoint_auth_methods_supported": ["none", "client_secret_post"],
                "authorization_response_iss_parameter_supported": role != "silent issuer",
            });
            match role {
                "other issuer" => rules["issuer"] = json!(format!("{own}/tenant/")),
                "plain only" => rules["code_challenge_methods_supported"] = json!(["plain"]),
                "no protection" => rules["code_challenge_methods_supported"] = Value::Null,
                "plain http" => rules["token_endpoint"] = json!("http://192.168.0.1/token"),
                "page inside" => {
                    rules["authorization_endpoint"] = json!("https://192.168.0.1/page");
                }
                "page outside" => {
                    rules["authorization_endpoint"] = json!("https://1.1.1.1/page");
                }
                "no register" => rules["registration_endpoint"] = Value::Null,
                "basic" => rules["token_endpoint_auth_methods_supported"] = Value::Null,
                _ => {}
            }
            rules
        }
        "/register" => json!({"client_id": "client-1"}),
        "/token" if role == "moves" => {
            let away = [(header::LOCATION, "/elsewhere")];
            return (StatusCode::TEMPORARY_REDIRECT, away).into_response();
        }
        "/token" if form["grant_type"] == "refresh_token" && role == "forgets" => {
            let gone = json!({"error": "invalid_grant"}).to_string();
            return (StatusCode::BAD_REQUEST, gone).into_response();
        }
        "/token"
            if role == "lost client"
                || (role == "loses client" && form["grant_type"] == "refresh_token") =>
        {
            let unknown = json!({"error": "invalid_client"}).to_string();
            return (StatusCode::UNAUTHORIZED, unknown).into_response();
        }
        "/token" if form["grant_type"] == "refresh_token" => json!({
            "access_token": "key-2",
            "token_type": "bearer",
            "refresh_token": (role == "replaces").then_some("refresh-2"),
        }),
        "/token" => json!({
            "access_token": "key-1",
            "token_type": if role == "other key" { "mac" } else { "Bearer" },
            "expires_in": 3600,
            "refresh_token": (role != "no refresh").then_some("refresh-1"),
            "scope": (role == "gives less").then_some("offline_access"),
        }),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    reply.to_string().into_response()
}

struct Case {
    own: String,
    seen: Seen,
    address: Address,
}

impl Case {
    async fn new(role: &'static str) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let own = format!("http://{}", listener.local_addr().unwrap());
        let seen = Seen::default();
        let server = Server {
            role,
            own: own.clone(),
            seen: seen.clone(),
        };
        let app = Router::new().fallback(any(handle)).with_state(server);
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let address = Address {
            url: format!("{own}/mcp"),
            token: None,
            reach: Reach::ThisComputer,
        };
        Self { own, seen, address }
    }

    async fn find(&self) -> Result<SignInServer, Fault> {
        SignInServer::find(&self.address, &Challenge::default(), None, LIMIT).await
    }

    async fn begin(&self) -> SignIn {
        let server = self.find().await.unwrap();
        let client = server.register(REDIRECT).await.unwrap();
        server.begin(client, REDIRECT).unwrap()
    }

    fn answer(&self, sign_in: &SignIn, extra: &[(&str, &str)]) -> String {
        Serializer::new(String::new())
            .append_pair("state", sign_in.state())
            .extend_pairs(extra)
            .finish()
    }

    async fn grant(&self) -> Result<Grant, Fault> {
        let sign_in = self.begin().await;
        let issuer = format!("{}/tenant", self.own);
        let answer = self.answer(&sign_in, &[("code", "code-1"), ("iss", &issuer)]);
        sign_in.finish(&answer).await
    }

    fn sent(&self, path: &str) -> Vec<(HeaderMap, String)> {
        let seen = self.seen.lock().unwrap();
        let sent = seen.iter().filter(|(p, _, _)| p == path);
        sent.map(|(_, headers, body)| (headers.clone(), body.clone()))
            .collect()
    }

    fn form(&self, at: usize) -> HashMap<String, String> {
        let (_, body) = &self.sent("/token")[at];
        parse(body.as_bytes()).into_owned().collect()
    }
}

#[tokio::test]
async fn a_sign_in_gives_a_key_for_that_server_only() {
    let case = Case::new("honest").await;
    let sign_in = case.begin().await;
    let page = Url::parse(sign_in.page()).unwrap();
    let asked: HashMap<String, String> = page.query_pairs().into_owned().collect();
    assert_eq!(page.path(), "/page");
    assert_eq!(asked["theme"], "dark");
    assert_eq!(asked["client_id"], "client-1");
    assert_eq!(asked["redirect_uri"], REDIRECT);
    assert_eq!(asked["resource"], case.address.url);
    assert_eq!(asked["scope"], "files:read offline_access");
    assert_eq!(asked["code_challenge_method"], "S256");

    let issuer = format!("{}/tenant", case.own);
    let answer = case.answer(&sign_in, &[("code", "code-1"), ("iss", &issuer)]);
    let grant = sign_in.finish(&answer).await.unwrap();
    let sent = case.form(0);
    let hashed = URL_SAFE_NO_PAD.encode(Sha256::digest(&sent["code_verifier"]));
    assert_eq!(hashed, asked["code_challenge"]);
    assert_eq!(sent["code"], "code-1");
    assert_eq!(sent["client_id"], "client-1");
    assert_eq!(sent["redirect_uri"], REDIRECT);
    assert_eq!(sent["resource"], case.address.url);
    assert_eq!(grant.address().url, case.address.url);
    assert_eq!(grant.address().token.as_deref(), Some("key-1"));
    assert!(grant.ends().unwrap() > SystemTime::now());

    let (_, registered) = &case.sent("/register")[0];
    let registered: Value = serde_json::from_str(registered).unwrap();
    assert_eq!(registered["application_type"], "native");
    assert_eq!(registered["redirect_uris"], json!([REDIRECT]));
}

#[tokio::test]
async fn two_sign_ins_share_no_secret() {
    let case = Case::new("honest").await;
    let (one, two) = (case.begin().await, case.begin().await);
    assert_ne!(one.state(), two.state());
    let answer = case.answer(&one, &[("code", "code-1")]);
    assert!(two.finish(&answer).await.is_err());
    assert!(case.sent("/token").is_empty());
}

#[tokio::test]
async fn a_server_that_describes_only_its_root_is_understood() {
    let case = Case::new("at the root").await;
    let sign_in = case.begin().await;
    let page = Url::parse(sign_in.page()).unwrap();
    let asked: HashMap<String, String> = page.query_pairs().into_owned().collect();
    assert_eq!(asked["resource"], case.own);
    assert!(!asked.contains_key("scope"));
}

#[tokio::test]
async fn a_sign_in_that_describes_itself_wrongly_is_refused() {
    for role in [
        "other resource",
        "resource beside",
        "other issuer",
        "plain only",
        "no protection",
    ] {
        let found = case_fault(role).await;
        assert!(matches!(found, Some(Fault::Refused(_))), "{role} {found:?}");
    }
    let inside = case_fault("page inside").await;
    assert!(matches!(inside, Some(Fault::NotSent(_))), "{inside:?}");
}

#[tokio::test]
async fn a_server_on_this_computer_may_send_people_to_a_public_page() {
    let fault = case_fault("page outside").await;
    assert_eq!(fault, None);
}

async fn case_fault(role: &'static str) -> Option<Fault> {
    Case::new(role).await.find().await.err()
}

#[tokio::test]
async fn a_code_is_not_sent_to_an_address_inside_the_network() {
    let answer = Case::new("plain http").await.grant().await.err();
    assert!(matches!(answer, Some(Fault::NotSent(_))), "{answer:?}");
}

#[tokio::test]
async fn a_code_does_not_follow_a_redirect() {
    let case = Case::new("moves").await;
    assert!(case.grant().await.is_err());
    assert!(case.sent("/elsewhere").is_empty());
}

#[tokio::test]
async fn a_public_server_cannot_send_lumen_to_this_computer() {
    let case = Case::new("honest").await;
    let address = Address {
        url: "https://tools.example/mcp".into(),
        token: None,
        reach: Reach::Public,
    };
    let place = format!("{}/.well-known/oauth-protected-resource/mcp", case.own);
    for metadata in [place.clone(), place.replace("http:", "https:")] {
        let challenge = Challenge {
            metadata: Some(metadata),
            scope: None,
        };
        let found = SignInServer::find(&address, &challenge, None, LIMIT)
            .await
            .err();
        assert!(matches!(found, Some(Fault::NotSent(_))), "{found:?}");
    }
    assert!(case.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_wrong_answer_never_reaches_the_sign_in_server() {
    let case = Case::new("honest").await;
    let issuer = format!("{}/tenant", case.own);
    let other = format!("{issuer}/");
    let answers: [&[(&str, &str)]; 6] = [
        &[("code", "c")],
        &[("code", "c"), ("iss", &other)],
        &[("code", "c"), ("iss", &issuer), ("iss", &other)],
        &[("code", "c"), ("iss", &issuer), ("state", "again")],
        &[("code", "c"), ("code", "d"), ("iss", &issuer)],
        &[("iss", &issuer)],
    ];
    for extra in answers {
        let sign_in = case.begin().await;
        let answer = case.answer(&sign_in, extra);
        let fault = sign_in.finish(&answer).await.err();
        assert!(matches!(fault, Some(Fault::Refused(_))), "{extra:?}");
    }
    let foreign = format!("state=other&code=c&iss={issuer}");
    for answer in [foreign.as_str(), "code=c", "state=&code=c", ""] {
        assert!(case.begin().await.finish(answer).await.is_err());
    }
    assert!(case.sent("/token").is_empty());
}

#[tokio::test]
async fn an_error_is_shown_only_when_it_comes_from_the_right_server() {
    let case = Case::new("honest").await;
    let issuer = format!("{}/tenant", case.own);
    let sign_in = case.begin().await;
    let right = case.answer(&sign_in, &[("error", "access_denied"), ("iss", &issuer)]);
    let fault = sign_in.finish(&right).await.err();
    assert_eq!(fault, Some(Fault::Refused("access_denied".into())));

    let sign_in = case.begin().await;
    let wrong = case.answer(
        &sign_in,
        &[("error", "call 555"), ("iss", "https://x.example")],
    );
    let fault = sign_in.finish(&wrong).await.err().unwrap();
    assert!(!fault.to_string().contains("555"), "{fault}");
}

#[tokio::test]
async fn a_server_that_never_names_itself_may_stay_silent() {
    let case = Case::new("silent issuer").await;
    let sign_in = case.begin().await;
    let answer = case.answer(&sign_in, &[("code", "code-1")]);
    assert!(sign_in.finish(&answer).await.is_ok());
}

#[tokio::test]
async fn a_client_is_only_used_where_it_was_given() {
    let (one, two) = (Case::new("honest").await, Case::new("honest").await);
    let client = one.find().await.unwrap().register(REDIRECT).await.unwrap();
    let server = two.find().await.unwrap();
    let refused = server.begin(client.clone(), REDIRECT).err();
    assert!(matches!(refused, Some(Fault::NotSent(_))), "{refused:?}");
    assert!(one.find().await.unwrap().begin(client, REDIRECT).is_ok());
}

#[tokio::test]
async fn a_client_secret_goes_the_way_the_server_asks_for() {
    for role in ["no register", "basic"] {
        let case = Case::new(role).await;
        let server = case.find().await.unwrap();
        assert_eq!(server.registers(), role == "basic");
        let client = server.client("me:1".into(), Some("s&cret".into())).unwrap();
        let sign_in = server.begin(client, REDIRECT).unwrap();
        let issuer = format!("{}/tenant", case.own);
        let answer = case.answer(&sign_in, &[("code", "code-1"), ("iss", &issuer)]);
        sign_in.finish(&answer).await.unwrap();
        let (headers, body) = &case.sent("/token")[0];
        if role == "basic" {
            assert_eq!(headers[header::AUTHORIZATION], "Basic bWUlM0ExOnMlMjZjcmV0");
            assert!(!body.contains("cret"), "{body}");
        } else {
            assert!(!headers.contains_key(header::AUTHORIZATION));
            assert_eq!(case.form(0)["client_secret"], "s&cret");
        }
    }
}

#[tokio::test]
async fn a_server_without_registration_says_so() {
    let server = Case::new("no register").await.find().await.unwrap();
    let refused = server.register(REDIRECT).await.err();
    assert!(matches!(refused, Some(Fault::Refused(_))), "{refused:?}");
}

#[tokio::test]
async fn only_a_bearer_key_is_taken() {
    let refused = Case::new("other key").await.grant().await.err();
    assert!(matches!(refused, Some(Fault::Refused(_))), "{refused:?}");
}

#[tokio::test]
async fn a_key_is_renewed_and_keeps_what_the_server_does_not_replace() {
    let case = Case::new("honest").await;
    let renewed = case.grant().await.unwrap().renew().await.unwrap();
    assert_eq!(renewed.address().token.as_deref(), Some("key-2"));
    assert_eq!(renewed.ends(), None);
    renewed.renew().await.unwrap();
    let sent = case.form(2);
    assert_eq!(sent["refresh_token"], "refresh-1");
    assert_eq!(sent["resource"], case.address.url);
}

#[tokio::test]
async fn a_key_that_cannot_be_renewed_asks_for_a_new_sign_in() {
    let grant = Case::new("forgets").await.grant().await.unwrap();
    let asks = Fault::SignInNeeded(Challenge::default());
    assert_eq!(grant.renew().await.err(), Some(asks));
}

#[tokio::test]
async fn a_replaced_refresh_key_is_used_the_next_time() {
    let case = Case::new("replaces").await;
    let renewed = case.grant().await.unwrap().renew().await.unwrap();
    renewed.renew().await.unwrap();
    assert_eq!(case.form(1)["refresh_token"], "refresh-1");
    assert_eq!(case.form(2)["refresh_token"], "refresh-2");
}

#[tokio::test]
async fn a_kept_sign_in_works_again_without_its_short_key() {
    let case = Case::new("replaces").await;
    let grant = case.grant().await.unwrap();
    let kept = grant.as_kept();
    assert!(!kept.contains("key-1") && kept.contains("refresh-1"));
    let again = Grant::from_kept(&kept).unwrap();
    assert_eq!(again.ends(), Some(SystemTime::UNIX_EPOCH));
    assert_eq!(again.address().url, case.address.url);
    assert_eq!(again.as_kept(), kept);
    let renewed = again.renew().await.unwrap();
    assert_eq!(renewed.address().token.as_deref(), Some("key-2"));
    assert_eq!(case.form(1), {
        grant.renew().await.unwrap();
        case.form(2)
    });
}

#[tokio::test]
async fn a_sign_in_that_cannot_be_renewed_is_kept_with_its_key() {
    let grant = Case::new("no refresh").await.grant().await.unwrap();
    let again = Grant::from_kept(&grant.as_kept()).unwrap();
    assert_eq!(again.address().token.as_deref(), Some("key-1"));
    let since = |g: &Grant| {
        g.ends()
            .unwrap()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    };
    assert_eq!(since(&again), since(&grant));
}

#[test]
fn a_plain_key_is_not_taken_for_a_sign_in() {
    for text in ["", "sk-1", "{}", "lumen-sign-in-1:", "lumen-sign-in-1:{}"] {
        assert!(Grant::from_kept(text).is_none(), "{text}");
    }
}

#[tokio::test]
async fn a_client_that_the_sign_in_server_forgot_must_be_registered_again() {
    let fault = Case::new("lost client").await.grant().await.err();
    assert_eq!(fault, Some(Fault::ClientUnknown));
    let grant = Case::new("loses client").await.grant().await.unwrap();
    assert_eq!(grant.renew().await.err(), Some(Fault::ClientUnknown));
}

#[tokio::test]
async fn a_sign_in_server_cannot_borrow_the_name_of_another() {
    for role in [
        "borrowed name",
        "borrowed name with a key",
        "issuer with a query",
        "issuer with a fragment",
    ] {
        let case = Case::new(role).await;
        assert!(case.find().await.is_err(), "{role}");
        let asked = case.seen.lock().unwrap();
        assert!(asked.iter().all(|(path, _, _)| !path.contains("tenant")));
    }
    let case = Case::new("honest").await;
    let server = case.find().await.unwrap();
    assert_eq!(server.issuer(), format!("{}/tenant", case.own));
    assert_eq!(format!("http://{}", server.host()), case.own);
}

#[tokio::test]
async fn the_whole_search_has_one_time_limit() {
    let case = Case::new("slow").await;
    let clock = Instant::now();
    let limit = Duration::from_millis(500);
    let found = SignInServer::find(&case.address, &Challenge::default(), None, limit).await;
    assert!(matches!(found.err(), Some(Fault::Unknown(_))));
    assert!(clock.elapsed() < Duration::from_millis(750));
}

#[tokio::test]
async fn a_very_long_description_is_refused() {
    assert!(case_fault("very long").await.is_some());
}

#[tokio::test]
async fn the_place_named_in_the_challenge_is_used() {
    let case = Case::new("described elsewhere").await;
    assert!(case.find().await.is_err());
    let challenge = Challenge {
        metadata: Some(format!("{}/described", case.own)),
        scope: None,
    };
    let found = SignInServer::find(&case.address, &challenge, None, LIMIT).await;
    assert_eq!(found.unwrap().issuer(), format!("{}/tenant", case.own));
}

#[tokio::test]
async fn more_rights_are_asked_together_with_the_ones_that_were_given() {
    for (role, expected) in [
        (
            "honest",
            &["files:read", "files:write", "offline_access"][..],
        ),
        ("gives less", &["files:write", "offline_access"]),
    ] {
        let case = Case::new(role).await;
        let grant = case.grant().await.unwrap();
        let challenge = Challenge {
            metadata: None,
            scope: Some("files:write".into()),
        };
        let server = SignInServer::find(&case.address, &challenge, Some(&grant), LIMIT);
        let scope = server.await.unwrap().scope().clone();
        assert!(scope.iter().eq(expected.iter()), "{role} {scope:?}");
    }
}
