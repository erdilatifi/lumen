use std::path::Path;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::{IntoResponse, Redirect};
use axum::routing::get;
use lumen_core::config::PipelineConfig;
use lumen_server::discover::{LocalServer, discover};
use lumen_server::{Engine, ServerConfig};
use lumen_store::Role;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tower::ServiceExt;

async fn serve(app: Router) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    port
}

fn listing(data: Value) -> Router {
    Router::new().route(
        "/v1/models",
        get(move || async move { axum::Json(json!({ "object": "list", "data": data })) }),
    )
}

async fn closed_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

#[tokio::test]
async fn a_model_server_is_found_with_its_models_and_a_closed_port_is_left_out() {
    let port = serve(listing(json!([{ "id": "small:1b" }, { "id": "other" }]))).await;
    let closed = closed_port().await;
    let found = discover(&[("Closed", closed), ("Fake", port)]).await;
    assert_eq!(
        found,
        [LocalServer {
            name: "Fake".into(),
            base_url: format!("http://127.0.0.1:{port}/v1"),
            models: vec!["small:1b".into(), "other".into()],
        }]
    );
}

#[tokio::test]
async fn an_answer_that_is_not_a_list_of_models_is_not_a_model_server() {
    let page = serve(Router::new().route("/v1/models", get(|| async { "<html></html>" }))).await;
    let locked = serve(Router::new().route(
        "/v1/models",
        get(|| async { (StatusCode::UNAUTHORIZED, r#"{"data":[{"id":"m"}]}"#) }),
    ))
    .await;
    let empty = serve(listing(json!([]))).await;
    let nameless = serve(listing(json!([{ "object": "model" }]))).await;
    let lumen = serve(listing(
        json!([{ "id": "lumen/notes", "owned_by": "lumen" }]),
    ))
    .await;
    let places = [
        ("page", page),
        ("locked", locked),
        ("empty", empty),
        ("nameless", nameless),
        ("lumen", lumen),
    ];
    assert_eq!(discover(&places).await, []);
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let real = serve(listing(json!([{ "id": "m" }]))).await;
    let target = format!("http://127.0.0.1:{real}/v1/models");
    let moved = serve(Router::new().route(
        "/v1/models",
        get(move || async move { Redirect::temporary(&target) }),
    ))
    .await;
    assert_eq!(discover(&[("moved", moved)]).await, []);
}

#[tokio::test]
async fn a_server_that_stays_silent_or_answers_too_much_is_left_out() {
    let silent = serve(Router::new().route(
        "/v1/models",
        get(|| async {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            axum::Json(json!({ "data": [{ "id": "m" }] })).into_response()
        }),
    ))
    .await;
    let huge = serve(listing(json!([{ "id": "m", "note": "x".repeat(2 << 20) }]))).await;
    let started = std::time::Instant::now();
    assert_eq!(discover(&[("silent", silent), ("huge", huge)]).await, []);
    assert!(started.elapsed().as_secs() < 10);
}

fn engine(dir: &Path) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: Vec::new(),
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 60_000,
        latency_budget_ms: 20_000,
        no_llm: true,
        verify_open: false,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling: Default::default(),
        capture_verify: true,
        retention_days: 90,
        review: Default::default(),
        consolidation: Default::default(),
    })
    .unwrap()
}

fn key(engine: &Engine, role: Role) -> String {
    let key = lumen_server::api::guard::generate_key();
    engine
        .store
        .insert_api_key(
            "test",
            &key[..12],
            &lumen_server::api::guard::hash_key(&key),
            &["*".to_string()],
            Some(role),
        )
        .unwrap();
    key
}

#[tokio::test]
async fn only_the_owner_or_an_admin_may_look_for_local_servers() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let router = lumen_server::api::router(engine.clone());
    for (role, expected) in [
        (Role::Editor, StatusCode::FORBIDDEN),
        (Role::Admin, StatusCode::OK),
    ] {
        let request = Request::get("/v1/local-servers")
            .header(
                header::AUTHORIZATION,
                format!("Bearer {}", key(&engine, role)),
            )
            .body(Body::empty())
            .unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), expected);
    }
}

#[test]
fn the_openapi_document_lists_the_local_servers_route() {
    let spec: Value = serde_json::from_str(&lumen_server::api::openapi_json()).unwrap();
    assert!(spec["paths"]["/v1/local-servers"]["get"].is_object());
}
