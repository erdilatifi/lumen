use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_core::types::LlmPolicy;
use lumen_server::share::{
    LICENCE_ID, Payload, Policy, Rejection, batch, open, package, withdrawal_request,
};
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    ClaimDraft, ClaimEvidence, ClaimRecord, EvalCase, Judgement, Label, LabelStream, ReviewMode,
    Sampling,
};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use tower::ServiceExt;

const SOURCE: &str = "Rust 1.0 shipped in 2015 with Cargo. Ask ana@example.org for the history.";
const CLAIM: &str = "Rust 1.0 shipped in 2015 with Cargo.";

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
        sampling: Sampling::default(),
        capture_verify: true,
        retention_days: 90,
        review: Default::default(),
        consolidation: Default::default(),
    })
    .unwrap()
}

struct Seeded {
    claim: String,
    model: &'static str,
    collection: Option<String>,
}

impl Default for Seeded {
    fn default() -> Self {
        Self {
            claim: CLAIM.into(),
            model: "lexical",
            collection: None,
        }
    }
}

fn database(dir: &Path) -> Connection {
    Connection::open(dir.join("lumen.db")).unwrap()
}

fn seed(engine: &Engine, dir: &Path, name: &str, how: Seeded) -> ClaimRecord {
    let trace: lumen_store::TraceRecord = serde_json::from_value(json!({
        "id": name, "collection_id": how.collection, "index_id": null, "kind": "verify",
        "origin": "api", "query": "", "answer": null, "abstained": false,
        "confidence": null, "coverage": null, "top_score": null, "generator": null,
        "timings": lumen_core::events::StageTimings::default(), "hits": [],
        "sources": [{
            "tag": "s1", "document_id": "doc", "revision": 1, "chunk_ids": [],
            "start": 0, "end": SOURCE.chars().count(), "text": SOURCE, "tokens": 12, "score": 0.9
        }],
        "claims": [], "abstain": null, "status": null, "shown_answer": null, "created_at": 1
    }))
    .unwrap();
    let record = ClaimRecord::new(
        ClaimDraft {
            trace_id: name.into(),
            collection_id: how.collection,
            sentence_index: 0,
            claim_text: how.claim,
            evidence: vec![ClaimEvidence::new(
                "doc",
                Some("1".into()),
                0,
                SOURCE.chars().count(),
                SOURCE,
            )],
            verdict: "supported".into(),
            score: 0.9,
            scores: json!({}),
            model_id: how.model.into(),
            backend: "lexical".into(),
            probability: 0.5,
            disagreement: false,
            created_at: 1_000,
        },
        &Sampling::default(),
    );
    engine
        .store
        .insert_trace_with_claims(&trace, std::slice::from_ref(&record))
        .unwrap();
    label(engine, &record.id, "owner", Label::Supported);
    database(dir)
        .execute(
            "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic, votes, blind_votes,
             champion_supported, run_id, updated_at) VALUES (?1, 'trusted', 1, 0.97, 0.9, 1, 1, 1, 'run', 1)",
            params![record.id],
        )
        .unwrap();
    record
}

fn label(engine: &Engine, claim: &str, principal: &str, label: Label) -> String {
    let labeller = engine.store.labeller_for_principal(principal).unwrap();
    engine
        .store
        .insert_judgement(&Judgement::new(
            claim,
            &labeller.id,
            label,
            ReviewMode::Blind,
            LabelStream::Audit,
            json!({}),
        ))
        .unwrap();
    labeller.id
}

async fn call(
    engine: &Arc<Engine>,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(
            body.map(|b| Body::from(b.to_string()))
                .unwrap_or_else(Body::empty),
        )
        .unwrap();
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 16 << 20)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn item(engine: &Arc<Engine>, claim: &str) -> Value {
    let (status, list) = call(engine, "GET", "/v1/share/claims", None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    list["claims"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["claim_id"] == claim)
        .cloned()
        .unwrap_or(Value::Null)
}

async fn consent(engine: &Arc<Engine>, claim: &str) -> (StatusCode, Value) {
    let shown = item(engine, claim).await;
    call(
        engine,
        "PUT",
        &format!("/v1/claims/{claim}/consent"),
        Some(json!({ "licence": LICENCE_ID, "content_hash": shown["content_hash"], "redact": [] })),
    )
    .await
}

fn policy(engine: &Engine) -> Policy {
    Policy::load(&engine.store).unwrap()
}

fn rejections(engine: &Engine) -> Vec<(String, Rejection)> {
    batch(&engine.store, &policy(engine), None)
        .unwrap()
        .rejected
}

#[tokio::test]
async fn packaging_rejects_an_unconsented_claim() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let claim = seed(&e, dir.path(), "t1", Seeded::default());
    assert_eq!(
        rejections(&e),
        vec![(claim.id.clone(), Rejection::Unconsented)]
    );
    let error = batch(&e.store, &policy(&e), Some(std::slice::from_ref(&claim.id))).unwrap_err();
    assert!(error.to_string().contains("consented"), "{error}");
    let empty = batch(&e.store, &policy(&e), None).unwrap();
    let out = dir.path().join("package.json");
    assert!(package(&e.store, dir.path(), &empty, &empty.approval(), &out).is_err());
    assert!(!out.exists());
}

#[tokio::test]
async fn packaging_rejects_a_decido_claim_even_with_consent() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let claim = seed(
        &e,
        dir.path(),
        "t1",
        Seeded {
            model: "Decido-1-26B-A4B",
            ..Seeded::default()
        },
    );
    let shown = item(&e, &claim.id).await;
    assert!(
        shown["blocked"].as_str().unwrap().contains("forbid"),
        "{shown}"
    );
    let (status, _) = consent(&e, &claim.id).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let labeller = e.store.labeller_for_principal("owner").unwrap();
    e.store
        .give_share_consent(&lumen_store::ShareConsent {
            claim_id: claim.id.clone(),
            labeller_id: labeller.id,
            content_hash: shown["content_hash"].as_str().unwrap().into(),
            redactions: Vec::new(),
            licence: LICENCE_ID.into(),
            consented_at: 1,
        })
        .unwrap();
    assert_eq!(
        rejections(&e),
        vec![(claim.id.clone(), Rejection::ForbiddenSource)]
    );
}

#[tokio::test]
async fn packaging_rejects_claims_that_match_an_evaluation_set() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let collection = e
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
    let claim = seed(&e, dir.path(), "t1", Seeded::default());
    assert_eq!(consent(&e, &claim.id).await.0, StatusCode::OK);
    assert!(rejections(&e).is_empty());
    let set = e.store.eval_set(&collection.id, "gold", None).unwrap();
    e.store
        .put_eval_cases(&[EvalCase {
            id: "case".into(),
            eval_set_id: set.id,
            question: "When did Rust 1.0 ship?".into(),
            answer: Some(CLAIM.into()),
            gold_spans: Vec::new(),
            anchors: Vec::new(),
            kind: "answerable".into(),
            source: "manual".into(),
            split: "test".into(),
            stale: false,
            review: "accepted".into(),
            trace_id: None,
            created_at: 1,
        }])
        .unwrap();
    assert_eq!(rejections(&e), vec![(claim.id.clone(), Rejection::EvalSet)]);
}

#[tokio::test]
async fn packaging_rejects_holdout_claims_and_claims_in_a_given_file() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let held = seed(&e, dir.path(), "t1", Seeded::default());
    database(dir.path())
        .execute(
            "INSERT INTO holdouts (id, scope, claim_ids, queries_used, query_budget) VALUES ('h', 'deployment', ?1, 0, 1)",
            params![json!([held.id]).to_string()],
        )
        .unwrap();
    assert_eq!(rejections(&e), vec![(held.id.clone(), Rejection::EvalSet)]);

    database(dir.path())
        .execute("DELETE FROM holdouts", [])
        .unwrap();
    let file = dir.path().join("eval.jsonl");
    std::fs::write(&file, json!({ "claim": CLAIM, "label": 1 }).to_string()).unwrap();
    let mut listed = policy(&e);
    listed.eval.add_file(&file).unwrap();
    let out = batch(&e.store, &listed, None).unwrap();
    assert_eq!(out.rejected, vec![(held.id, Rejection::EvalSet)]);
}

#[tokio::test]
async fn a_blocked_collection_is_never_packaged() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let collection = e
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
    let claim = seed(
        &e,
        dir.path(),
        "t1",
        Seeded {
            collection: Some(collection.id.clone()),
            ..Seeded::default()
        },
    );
    e.store
        .set_setting(
            lumen_server::share::BLOCKED_KEY,
            &json!([collection.id]).to_string(),
        )
        .unwrap();
    assert_eq!(
        rejections(&e),
        vec![(claim.id, Rejection::BlockedCollection)]
    );
}

#[tokio::test]
async fn a_consented_claim_is_packaged_signed_and_can_be_withdrawn() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let claim = seed(&e, dir.path(), "secret-trace", Seeded::default());
    let shown = item(&e, &claim.id).await;
    assert_eq!(shown["state"], "not_shared");
    assert!(shown["evidence"][0].as_str().unwrap().contains("[EMAIL]"));

    let (status, after) = consent(&e, &claim.id).await;
    assert_eq!(status, StatusCode::OK, "{after}");
    assert_eq!(after["state"], "shared");
    let judgement = &e.store.judgements_for_claim(&claim.id).unwrap()[0];
    assert_eq!(judgement.licence.as_deref(), Some(LICENCE_ID));

    let ready = batch(&e.store, &policy(&e), None).unwrap();
    let out = dir.path().join("package.json");
    assert!(package(&e.store, dir.path(), &ready, "wrong", &out).is_err());
    package(&e.store, dir.path(), &ready, &ready.approval(), &out).unwrap();
    let body = std::fs::read_to_string(&out).unwrap();
    for private in [
        "ana@example.org",
        "secret-trace",
        claim.id.as_str(),
        "owner",
        "doc\"",
    ] {
        assert!(!body.contains(private), "{private}: {body}");
    }
    let Payload::Contribution {
        records, licence, ..
    } = open(&body).unwrap()
    else {
        panic!("not a contribution")
    };
    assert_eq!(licence.id, LICENCE_ID);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].claim, CLAIM);
    assert_eq!(records[0].label, "supported");
    assert_eq!(records[0].reliability, "unmeasured");
    assert!(package(&e.store, dir.path(), &ready, &ready.approval(), &out).is_err());

    assert!(withdrawal_request(&e.store, dir.path(), &dir.path().join("none.json")).is_err());
    let (status, _) = call(
        &e,
        "DELETE",
        &format!("/v1/claims/{}/consent", claim.id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        rejections(&e),
        vec![(claim.id.clone(), Rejection::Unconsented)]
    );
    let request = dir.path().join("withdraw.json");
    let ids = withdrawal_request(&e.store, dir.path(), &request).unwrap();
    assert_eq!(ids, vec![records[0].id.clone()]);
    let body = std::fs::read_to_string(&request).unwrap();
    assert!(
        matches!(open(&body).unwrap(), Payload::Withdrawal { record_ids, .. } if record_ids == ids)
    );
}

#[tokio::test]
async fn consent_needs_the_licence_the_previewed_text_and_every_reviewer() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let claim = seed(&e, dir.path(), "t1", Seeded::default());
    let uri = format!("/v1/claims/{}/consent", claim.id);
    let shown = item(&e, &claim.id).await;
    let (status, _) = call(
        &e,
        "PUT",
        &uri,
        Some(json!({ "licence": "other", "content_hash": shown["content_hash"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &e,
        "PUT",
        &uri,
        Some(json!({ "licence": LICENCE_ID, "content_hash": shown["content_hash"], "redact": ["Cargo"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, preview) = call(
        &e,
        "POST",
        &format!("/v1/claims/{}/share", claim.id),
        Some(json!({ "redact": ["Cargo"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!preview["claim"].as_str().unwrap().contains("Cargo"));
    let (status, _) = call(
        &e,
        "PUT",
        &uri,
        Some(json!({ "licence": LICENCE_ID, "content_hash": preview["content_hash"], "redact": ["Cargo"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    label(&e, &claim.id, "key:second", Label::Supported);
    assert_eq!(item(&e, &claim.id).await["waiting_for"], 1);
    assert_eq!(
        rejections(&e),
        vec![(claim.id.clone(), Rejection::Unconsented)]
    );
}

#[tokio::test]
async fn an_unreviewed_claim_is_neither_listed_nor_consented() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let claim = seed(&e, dir.path(), "t1", Seeded::default());
    database(dir.path())
        .execute("DELETE FROM judgements", [])
        .unwrap();
    assert_eq!(item(&e, &claim.id).await, Value::Null);
    let (status, _) = call(
        &e,
        "PUT",
        &format!("/v1/claims/{}/consent", claim.id),
        Some(json!({ "licence": LICENCE_ID, "content_hash": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn the_readme_states_the_default_and_the_module_opens_no_connection() {
    let readme = include_str!("../../../README.md");
    assert!(readme.contains("Nothing is shared unless you consent"));
    for source in [
        include_str!("../src/share.rs"),
        include_str!("../src/api/share.rs"),
    ] {
        for network in ["reqwest", "TcpStream", "UdpSocket", "http://"] {
            assert!(!source.contains(network), "{network}");
        }
    }
}

#[test]
fn the_openapi_document_lists_the_share_routes() {
    let spec: Value = serde_json::from_str(&lumen_server::api::openapi_json()).unwrap();
    for path in [
        "/v1/share/claims",
        "/v1/claims/{id}/share",
        "/v1/claims/{id}/consent",
    ] {
        assert!(spec["paths"][path].is_object(), "{path}");
    }
}
