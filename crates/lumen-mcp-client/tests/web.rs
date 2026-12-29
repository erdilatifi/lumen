use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use lumen_mcp_client::{
    Address, Answer, Approval, ApprovedTool, Challenge, Connection, Fault, Limits, Reach, Route,
    ServerName, Standing,
};
use serde_json::{Map, Value, json};

type Seen = Arc<Mutex<Vec<(Method, HeaderMap, Value)>>>;

#[derive(Clone)]
struct Server {
    role: &'static str,
    seen: Seen,
}

fn answer(id: &Value, result: Value) -> Response {
    let body = json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string();
    ([(header::CONTENT_TYPE, "application/json")], body).into_response()
}

fn error(status: StatusCode, id: &Value, error: Value) -> Response {
    let body = json!({"jsonrpc": "2.0", "id": id, "error": error}).to_string();
    (status, body).into_response()
}

fn stream(text: String) -> Response {
    ([(header::CONTENT_TYPE, "text/event-stream")], text).into_response()
}

fn call(role: &str, id: &Value) -> Response {
    let done = json!({"content": [{"type": "text", "text": "done"}]});
    let message = json!({"jsonrpc": "2.0", "id": id, "result": done});
    match role {
        "streams" => stream(format!(
            ": wait\n\ndata: {}\n\ndata: {}\n\ndata: {message}\n\n",
            json!({"jsonrpc": "2.0", "method": "notifications/progress", "params": {}}),
            json!({"jsonrpc": "2.0", "id": 999_999, "result": {"content": []}}),
        )),
        "stream ends" => stream(": wait\n\n".into()),
        "hangs" => {
            let never =
                Body::from_stream(futures::stream::pending::<Result<Vec<u8>, std::io::Error>>());
            ([(header::CONTENT_TYPE, "text/event-stream")], never).into_response()
        }
        "too large" => answer(id, json!({"content": [], "x": "x".repeat(2 << 20)})),
        "crashes" => StatusCode::BAD_GATEWAY.into_response(),
        "forbids" => StatusCode::FORBIDDEN.into_response(),
        "signs out" => StatusCode::UNAUTHORIZED.into_response(),
        "wants more" => (
            StatusCode::FORBIDDEN,
            [(
                header::WWW_AUTHENTICATE,
                r#"Bearer error="insufficient_scope", scope="files:write", resource_metadata="https://a.example/m""#,
            )],
        )
            .into_response(),
        "moves" => (
            StatusCode::TEMPORARY_REDIRECT,
            [(header::LOCATION, "/elsewhere")],
        )
            .into_response(),
        "forgets" => StatusCode::NOT_FOUND.into_response(),
        "other id" => answer(&json!(999_999), done),
        _ => answer(id, done),
    }
}

async fn handle(
    State(server): State<Server>,
    method: Method,
    headers: HeaderMap,
    body: String,
) -> Response {
    let message: Value = serde_json::from_str(&body).unwrap_or_default();
    let older = matches!(server.role, "older" | "forgets");
    let seen = (method, headers, message.clone());
    server.seen.lock().unwrap().push(seen);
    let id = &message["id"];
    match message["method"].as_str().unwrap_or_default() {
        "server/discover" if older => StatusCode::BAD_REQUEST.into_response(),
        "server/discover" if server.role == "newer" => error(
            StatusCode::BAD_REQUEST,
            id,
            json!({"code": -32022, "message": "no", "data": {"supported": ["2099-01-01"]}}),
        ),
        "server/discover" => answer(
            id,
            json!({
                "resultType": "complete",
                "supportedVersions": ["2026-07-28"],
                "capabilities": {"tools": {}},
            }),
        ),
        "initialize" if older => {
            let started = json!({"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}});
            let mut response = answer(id, started);
            let session = "session-7".parse().unwrap();
            response.headers_mut().insert("mcp-session-id", session);
            response
        }
        "tools/list" => answer(
            id,
            json!({"tools": [{
                "name": "read",
                "inputSchema": {"type": "object", "properties": {
                    "region": {"type": "string", "x-mcp-header": "Region"},
                }},
            }]}),
        ),
        "tools/call" => call(server.role, id),
        _ => StatusCode::ACCEPTED.into_response(),
    }
}

async fn serve(role: &'static str) -> (String, Seen) {
    let seen = Seen::default();
    let server = Server {
        role,
        seen: seen.clone(),
    };
    let app = Router::new()
        .route("/{*path}", any(handle))
        .with_state(server);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{address}/mcp"), seen)
}

async fn open(url: &str, reach: Reach) -> Result<Connection, Fault> {
    let route = Route::Web(Address {
        url: url.into(),
        token: Some("key-1".into()),
        reach,
    });
    let limits = Limits {
        call: Duration::from_secs(3),
        message_bytes: 1024 * 1024,
        ..Limits::default()
    };
    Connection::open(ServerName::new("notes").unwrap(), route, limits).await
}

async fn approved(connection: &Connection) -> (Approval, ApprovedTool) {
    let listing = connection.tools().await.unwrap();
    let approval = Approval {
        digest: listing.tools[0].digest().to_owned(),
        class: None,
    };
    let Standing::Approved(tool) = listing.tools[0].standing(Some(&approval)) else {
        panic!("the tool is approved");
    };
    (approval, *tool)
}

async fn call_read(connection: &Connection) -> Result<Answer, Fault> {
    let (_, tool) = approved(connection).await;
    let arguments = Map::from_iter([("region".to_owned(), json!("é"))]);
    connection.call(&tool, &arguments).await
}

async fn called(role: &'static str) -> Result<Answer, Fault> {
    let (url, _) = serve(role).await;
    let connection = open(&url, Reach::ThisComputer).await.unwrap();
    call_read(&connection).await
}

#[tokio::test]
async fn a_new_server_gets_every_header_it_needs() {
    let (url, seen) = serve("plain").await;
    let connection = open(&url, Reach::ThisComputer).await.unwrap();
    assert_eq!(call_read(&connection).await.unwrap().text, "done");
    let seen = seen.lock().unwrap();
    let (_, headers, body) = seen.last().unwrap();
    for (name, value) in [
        ("authorization", "Bearer key-1"),
        ("mcp-protocol-version", "2026-07-28"),
        ("mcp-method", "tools/call"),
        ("mcp-name", "read"),
        ("mcp-param-region", "=?base64?w6k=?="),
    ] {
        assert_eq!(headers[name], value, "{name}");
    }
    let meta = &body["params"]["_meta"];
    assert_eq!(
        meta["io.modelcontextprotocol/protocolVersion"],
        "2026-07-28"
    );
}

#[tokio::test]
async fn an_older_server_keeps_its_session_until_the_end() {
    let (url, seen) = serve("older").await;
    let connection = open(&url, Reach::ThisComputer).await.unwrap();
    assert_eq!(connection.version(), "2025-06-18");
    assert_eq!(call_read(&connection).await.unwrap().text, "done");
    connection.close().await;
    let seen = seen.lock().unwrap();
    let started = seen
        .iter()
        .position(|(_, _, body)| body["method"] == "initialize")
        .unwrap();
    assert!(!seen[started].1.contains_key("mcp-session-id"));
    for (_, headers, body) in &seen[started + 1..] {
        assert_eq!(headers["mcp-session-id"], "session-7", "{body}");
    }
    assert_eq!(seen.last().unwrap().0, Method::DELETE);
}

#[tokio::test]
async fn a_server_with_only_unknown_versions_is_not_asked_again() {
    let (url, seen) = serve("newer").await;
    let refused = open(&url, Reach::ThisComputer).await.err();
    assert!(matches!(refused, Some(Fault::Refused(_))), "{refused:?}");
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_streamed_answer_is_read_past_other_messages() {
    assert_eq!(called("streams").await.unwrap().text, "done");
}

#[tokio::test]
async fn an_outcome_is_only_known_when_the_server_tells_it() {
    for role in ["stream ends", "hangs", "too large", "crashes", "other id"] {
        let answer = called(role).await;
        assert!(
            matches!(answer, Err(Fault::Unknown(_))),
            "{role} {answer:?}"
        );
    }
    assert!(matches!(called("forbids").await, Err(Fault::Refused(_))));
    let nothing_said = Fault::SignInNeeded(Challenge::default());
    assert_eq!(called("signs out").await, Err(nothing_said));
    let more = Challenge {
        metadata: Some("https://a.example/m".into()),
        scope: Some("files:write".into()),
    };
    assert_eq!(called("wants more").await, Err(Fault::SignInNeeded(more)));
}

#[tokio::test]
async fn an_ended_session_is_not_started_again_in_silence() {
    let answer = called("forgets").await;
    assert!(matches!(answer, Err(Fault::NotSent(_))), "{answer:?}");
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let (url, seen) = serve("moves").await;
    let connection = open(&url, Reach::ThisComputer).await.unwrap();
    assert!(call_read(&connection).await.is_err());
    let seen = seen.lock().unwrap();
    let calls = seen.iter().filter(|(_, _, b)| b["method"] == "tools/call");
    assert_eq!(calls.count(), 1);
}

#[tokio::test]
async fn only_the_chosen_kind_of_address_is_reached() {
    let (url, seen) = serve("plain").await;
    let inside = url.replace("http:", "https:");
    let named = url.replace("http://", "http://me:secret@");
    for (url, reach) in [
        (url.as_str(), Reach::Public),
        (inside.as_str(), Reach::Public),
        (named.as_str(), Reach::ThisComputer),
        ("http://192.168.0.1/mcp", Reach::ThisComputer),
        ("https://[::ffff:10.0.0.1]/mcp", Reach::Public),
        ("file:///etc/passwd", Reach::ThisComputer),
        ("not an address", Reach::Public),
    ] {
        let refused = open(url, reach).await.err();
        assert!(
            matches!(refused, Some(Fault::NotSent(_))),
            "{url} {refused:?}"
        );
    }
    let open_line = open(&url, Reach::Public).await.err().unwrap();
    assert!(open_line.to_string().contains("https"), "{open_line}");
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_approval_does_not_move_to_another_address() {
    let (before, _) = serve("plain").await;
    let connection = open(&before, Reach::ThisComputer).await.unwrap();
    let (approval, tool) = approved(&connection).await;
    let (other, _) = serve("plain").await;
    for url in [other, format!("{before}/deeper"), format!("{before}?key=1")] {
        let moved = open(&url, Reach::ThisComputer).await.unwrap();
        let listing = moved.tools().await.unwrap();
        let standing = listing.tools[0].standing(Some(&approval));
        assert!(matches!(standing, Standing::Changed), "{url}");
        let called = moved.call(&tool, &Map::new()).await;
        assert!(matches!(called, Err(Fault::NotSent(_))), "{url} {called:?}");
    }
    let same = open(&before, Reach::ThisComputer).await.unwrap();
    assert!(same.call(&tool, &Map::new()).await.is_ok());
}

#[tokio::test]
async fn the_shown_address_has_no_query() {
    let (url, _) = serve("plain").await;
    let connection = open(&format!("{url}?key=1"), Reach::ThisComputer)
        .await
        .unwrap();
    let shown = lumen_actions::Target::Service {
        name: "notes".into(),
        address: url,
    };
    assert_eq!(connection.target(), shown);
}
