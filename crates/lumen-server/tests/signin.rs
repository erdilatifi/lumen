use axum::Router;
use axum::http::StatusCode;
use axum::routing::post;
use lumen_llm::signin::openai::{Endpoints, SignIn};
use lumen_server::secrets::Secrets;
use lumen_server::signin::{keep, kept, renew, sign_out};
use serde_json::json;

const KEPT: &str = r#"{"client_id":"c","refresh":"first","plan_usage":true}"#;

async fn stub(revoke: StatusCode) -> SignIn {
    let app = Router::new()
        .route(
            "/token",
            post(|| async {
                json!({"access_token": "a", "refresh_token": "second", "expires_in": 3600})
                    .to_string()
            }),
        )
        .route("/revoke", post(move || async move { revoke }));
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

fn signed_in(secrets: &Secrets) -> lumen_store::SecretRef {
    let held = lumen_llm::signin::openai::Tokens::from_kept(KEPT).unwrap();
    keep(secrets, &held).unwrap().0
}

#[tokio::test]
async fn a_renewed_sign_in_replaces_the_old_one() {
    let secrets = Secrets::in_memory();
    let old = signed_in(&secrets);
    let sign_in = stub(StatusCode::OK).await;
    let (held, new) = renew(&sign_in, &secrets, &old, 100).await.unwrap().unwrap();
    assert_eq!(held.access.as_str(), "a");
    assert_eq!(
        kept(&secrets, &new).unwrap().unwrap().refresh.as_str(),
        "second"
    );
    assert!(!matches!(kept(&secrets, &old), Ok(Some(_))));
}

#[tokio::test]
async fn signing_out_removes_the_kept_sign_in_even_when_revoking_fails() {
    for status in [StatusCode::OK, StatusCode::INTERNAL_SERVER_ERROR] {
        let secrets = Secrets::in_memory();
        let name = signed_in(&secrets);
        let revoked = sign_out(&stub(status).await, &secrets, &name)
            .await
            .unwrap();
        assert_eq!(revoked.is_ok(), status.is_success());
        assert!(!matches!(kept(&secrets, &name), Ok(Some(_))));
    }
}
