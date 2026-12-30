use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_server::background::Machine;
use lumen_server::config::{ConsolidationConfig, ReviewConfig};
use lumen_server::night::{History, Occasion, Watch};
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    ClaimDraft, ClaimEvidence, ClaimRecord, LabelStream, LabelType, ReviewMode, Role, Sampling,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const SOURCE: &str = "Rust 1.0 shipped in 2015 with Cargo. Ownership moves values between owners.";
const CLAIM: &str = "Rust 1.0 shipped in 2015 with Cargo.";

fn engine(dir: &Path, review: ReviewConfig) -> Arc<Engine> {
    build(
        dir,
        review,
        Sampling {
            beta: 0.0,
            ..Sampling::default()
        },
    )
}

fn build(dir: &Path, review: ReviewConfig, sampling: Sampling) -> Arc<Engine> {
    build_with(dir, review, sampling, Default::default())
}

fn build_with(
    dir: &Path,
    review: ReviewConfig,
    sampling: Sampling,
    consolidation: ConsolidationConfig,
) -> Arc<Engine> {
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
        sampling,
        capture_verify: true,
        retention_days: 90,
        review,
        consolidation,
    })
    .unwrap()
}

fn plain(share: f64, budget: u32) -> ReviewConfig {
    ReviewConfig {
        daily_budget: budget,
        control_share: share,
    }
}

fn key(engine: &Engine, name: &str, role: Role) -> String {
    let key = lumen_server::api::guard::generate_key();
    engine
        .store
        .insert_api_key(
            name,
            &key[..12],
            &lumen_server::api::guard::hash_key(&key),
            &["*".to_string()],
            Some(role),
        )
        .unwrap();
    key
}

fn principal(engine: &Engine, name: &str) -> String {
    let id = engine
        .store
        .api_keys()
        .unwrap()
        .into_iter()
        .find(|k| k.name == name)
        .unwrap()
        .id;
    format!("key:{id}")
}

async fn call(
    engine: &Arc<Engine>,
    key: &str,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {key}"))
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

fn trace(id: &str) -> lumen_store::TraceRecord {
    serde_json::from_value(json!({
        "id": id, "collection_id": null, "index_id": null, "kind": "verify",
        "origin": "api", "query": "", "answer": null, "abstained": false,
        "confidence": null, "coverage": null, "top_score": null, "generator": null,
        "timings": lumen_core::events::StageTimings::default(), "hits": [],
        "sources": [{
            "tag": "s1", "document_id": "doc", "revision": 1, "chunk_ids": [],
            "start": 0, "end": SOURCE.chars().count(), "text": SOURCE, "tokens": 12, "score": 0.9
        }],
        "claims": [], "abstain": null, "status": null, "shown_answer": null, "created_at": 1
    }))
    .unwrap()
}

struct Seeded {
    sampling: Sampling,
    asker: Option<String>,
    origin: &'static str,
    verdict: &'static str,
    score: f64,
}

impl Default for Seeded {
    fn default() -> Self {
        Self {
            sampling: Sampling {
                audit_p: 1.0,
                beta: 0.0,
                ..Sampling::default()
            },
            asker: None,
            origin: "api",
            verdict: "supported",
            score: 0.93,
        }
    }
}

fn seed(engine: &Engine, name: &str, claim: &str, how: Seeded) -> ClaimRecord {
    let end = claim.chars().count().min(SOURCE.chars().count());
    let mut record = ClaimRecord::new(
        ClaimDraft {
            trace_id: name.to_string(),
            collection_id: None,
            sentence_index: 0,
            claim_text: claim.to_string(),
            evidence: vec![ClaimEvidence::new(
                "doc",
                Some("1".into()),
                0,
                end,
                &SOURCE.chars().take(end).collect::<String>(),
            )],
            verdict: how.verdict.into(),
            score: how.score,
            scores: json!({ "fast": { "verdict": how.verdict, "score": how.score } }),
            model_id: "verifier:secret-model@sha256:abc".into(),
            backend: "onnx".into(),
            probability: 0.5,
            disagreement: false,
            created_at: 1_000,
        },
        &how.sampling,
    );
    record.asker = how.asker;
    let mut traced = trace(name);
    traced.origin = how.origin.into();
    engine
        .store
        .insert_trace_with_claims(&traced, std::slice::from_ref(&record))
        .unwrap();
    record
}

fn quiet() -> Seeded {
    Seeded {
        sampling: Sampling {
            audit_p: 0.0,
            beta: 0.0,
            ..Sampling::default()
        },
        ..Seeded::default()
    }
}

fn label(label: &str, evidence_shown: &str) -> Value {
    json!({ "label": label, "evidence_shown": evidence_shown })
}

#[tokio::test]
async fn an_inline_dispute_is_queued_and_a_blind_label_is_stored_with_what_was_shown() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let alice = key(&engine, "alice", Role::Editor);
    let bob = key(&engine, "bob", Role::Editor);
    let claim = seed(&engine, "t1", CLAIM, quiet());

    let (status, empty) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        empty["item"].is_null(),
        "nothing is queued before a dispute"
    );

    let (status, result) = call(
        &engine,
        &alice,
        "POST",
        &format!("/v1/claims/{}/judgements", claim.id),
        Some(json!({ "stance": "dispute", "reason": "wrong_source" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{result}");
    assert_eq!(result["queued"], true);

    let alice_labeller = engine
        .store
        .labeller_by_principal(&principal(&engine, "alice"))
        .unwrap()
        .expect("a labeller exists after the first judgement");
    let inline = engine.store.judgements_for_claim(&claim.id).unwrap();
    assert_eq!(inline.len(), 1);
    assert_eq!(inline[0].labeller_id, alice_labeller.id);
    assert_eq!(inline[0].review_mode, ReviewMode::Inline);
    assert_eq!(inline[0].stream, LabelStream::Nominated);
    assert_eq!(inline[0].reason.as_deref(), Some("wrong_source"));
    assert_eq!(inline[0].label_type, LabelType::Human);

    let (_, next) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
    let item = &next["item"];
    assert_eq!(item["claim"], CLAIM);
    assert_eq!(item["sources"][0]["text"], SOURCE);
    let item_id = item["id"].as_str().unwrap().to_string();

    let (status, done) = call(
        &engine,
        &bob,
        "POST",
        &format!("/v1/review/{item_id}/label"),
        Some(json!({
            "label": "unsupported", "evidence_shown": "partly", "seconds": 7.5,
            "span": { "source": "s1", "start": 0, "end": 10 }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["progress"]["answered_today"], 1);

    let bob_labeller = engine
        .store
        .labeller_by_principal(&principal(&engine, "bob"))
        .unwrap()
        .unwrap();
    let blind: Vec<_> = engine
        .store
        .judgements_for_claim(&claim.id)
        .unwrap()
        .into_iter()
        .filter(|j| j.review_mode == ReviewMode::Blind)
        .collect();
    assert_eq!(blind.len(), 1);
    let stored = &blind[0];
    assert_eq!(stored.labeller_id, bob_labeller.id);
    assert_eq!(stored.label_type, LabelType::Human);
    assert_eq!(stored.stream, LabelStream::Nominated);
    assert_eq!(
        stored.shown, *item,
        "shown is exactly what the endpoint returned"
    );
    assert_eq!(stored.seconds, Some(7.5));
    assert_eq!(stored.evidence_shown.map(|e| e.as_str()), Some("partly"));
    assert_eq!(stored.item_id.as_deref(), Some(item_id.as_str()));
    assert_eq!(
        stored.span.as_ref().unwrap(),
        &json!({ "source": "s1", "start": 0, "end": 10 })
    );
    assert!(stored.reason.is_none());
}

#[tokio::test]
async fn a_blind_item_carries_no_verdict_score_model_or_other_judgements() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let alice = key(&engine, "alice", Role::Editor);
    let bob = key(&engine, "bob", Role::Editor);
    let claim = seed(&engine, "t1", CLAIM, Seeded::default());
    call(
        &engine,
        &alice,
        "POST",
        &format!("/v1/claims/{}/judgements", claim.id),
        Some(json!({ "stance": "dispute", "reason": "misread" })),
    )
    .await;

    let (_, next) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
    let keys: BTreeSet<_> = next.as_object().unwrap().keys().cloned().collect();
    assert_eq!(
        keys,
        BTreeSet::from(["item".to_string(), "progress".to_string()])
    );
    let item = next["item"].as_object().unwrap();
    let item_keys: BTreeSet<_> = item.keys().cloned().collect();
    assert_eq!(
        item_keys,
        BTreeSet::from(["id".to_string(), "claim".to_string(), "sources".to_string()])
    );
    for source in item["sources"].as_array().unwrap() {
        let source_keys: BTreeSet<_> = source.as_object().unwrap().keys().cloned().collect();
        assert_eq!(
            source_keys,
            BTreeSet::from(["id".to_string(), "title".to_string(), "text".to_string()])
        );
    }
    let text = next.to_string();
    for secret in [
        "secret-model",
        "onnx",
        "0.93",
        "wrong_source",
        "misread",
        "dispute",
    ] {
        assert!(!text.contains(secret), "{secret} leaked into {text}");
    }
    let label = call(
        &engine,
        &bob,
        "POST",
        &format!("/v1/review/{}/label", item["id"].as_str().unwrap()),
        Some(label("supported", "yes")),
    )
    .await;
    let reply: BTreeSet<_> = label.1.as_object().unwrap().keys().cloned().collect();
    assert_eq!(reply, BTreeSet::from(["progress".to_string()]));
}

#[tokio::test]
async fn planted_controls_look_like_real_items_are_graded_and_kept_for_the_label_model() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(1.0, 10));
    let bob = key(&engine, "bob", Role::Editor);
    for i in 0..3 {
        seed(&engine, &format!("t{i}"), CLAIM, Seeded::default());
    }

    let mut seen = Vec::new();
    for round in 0..3 {
        let (_, next) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
        let item = next["item"].clone();
        let item_id = item["id"].as_str().unwrap().to_string();
        let row = engine.store.review_item(&item_id).unwrap().unwrap();
        assert!(
            row.is_control(),
            "share 1.0 plants a control while bases remain"
        );
        let truth = row.control_truth.clone().unwrap();
        let kind = row.control_kind.clone().unwrap();
        if truth == "supported" {
            assert_eq!(kind, "positive");
            assert!(SOURCE.contains(item["claim"].as_str().unwrap()));
        } else {
            assert_ne!(item["claim"], CLAIM, "a negative control is a mutation");
            assert!(["date", "entity", "number", "negation"].contains(&kind.as_str()));
        }
        let answer = if round == 2 {
            "unsure"
        } else if (truth == "supported") == (round == 0) {
            "supported"
        } else {
            "unsupported"
        };
        let (status, _) = call(
            &engine,
            &bob,
            "POST",
            &format!("/v1/review/{item_id}/label"),
            Some(label(answer, "yes")),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let graded = engine.store.review_item(&item_id).unwrap().unwrap();
        let expected = match (round, truth.as_str()) {
            (2, _) => "unsure",
            (0, _) => "correct",
            _ => "incorrect",
        };
        assert_eq!(graded.outcome.as_deref(), Some(expected), "{round} {truth}");
        let judgement = engine.store.judgement_for_item(&item_id).unwrap().unwrap();
        assert_eq!(judgement.label_type, LabelType::Control);
        assert_eq!(judgement.stream, LabelStream::Control);
        assert_eq!(judgement.review_mode, ReviewMode::Blind);
        assert_eq!(judgement.shown, item);
        seen.push(item);
    }
    let shape =
        |v: &Value| -> BTreeSet<String> { v.as_object().unwrap().keys().cloned().collect() };
    assert_eq!(shape(&seen[0]), shape(&seen[1]));
}

#[tokio::test]
async fn a_control_is_never_built_from_the_labellers_own_answer() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(1.0, 10));
    let bob = key(&engine, "bob", Role::Editor);
    let mine = seed(
        &engine,
        "mine",
        CLAIM,
        Seeded {
            asker: Some(principal(&engine, "bob")),
            ..Seeded::default()
        },
    );
    let other = seed(&engine, "other", CLAIM, Seeded::default());

    let mut controls = 0;
    for _ in 0..4 {
        let (_, next) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
        let Some(id) = next["item"]["id"].as_str().map(String::from) else {
            break;
        };
        let row = engine.store.review_item(&id).unwrap().unwrap();
        if row.is_control() {
            controls += 1;
            assert_eq!(row.claim_id, other.id);
            assert_ne!(row.claim_id, mine.id);
        }
        call(
            &engine,
            &bob,
            "POST",
            &format!("/v1/review/{id}/label"),
            Some(label("supported", "yes")),
        )
        .await;
    }
    assert_eq!(controls, 1);
}

#[tokio::test]
async fn the_daily_budget_is_enforced_and_only_an_admin_changes_it() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let admin = key(&engine, "root", Role::Admin);
    let bob = key(&engine, "bob", Role::Editor);
    for i in 0..5 {
        seed(&engine, &format!("t{i}"), CLAIM, Seeded::default());
    }

    let (_, settings) = call(&engine, &bob, "GET", "/v1/review/settings", None).await;
    assert_eq!(settings["daily_budget"], 10);
    assert_eq!(settings["default_daily_budget"], 10);
    let (status, _) = call(
        &engine,
        &bob,
        "PUT",
        "/v1/review/settings",
        Some(json!({ "daily_budget": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(
        &engine,
        &admin,
        "PUT",
        "/v1/review/settings",
        Some(json!({ "daily_budget": 5000 })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, updated) = call(
        &engine,
        &admin,
        "PUT",
        "/v1/review/settings",
        Some(json!({ "daily_budget": 2 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["daily_budget"], 2);

    for done in 1..=2 {
        let (_, next) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
        assert_eq!(next["progress"]["answered_today"], done - 1);
        let id = next["item"]["id"].as_str().unwrap().to_string();
        let (_, reply) = call(
            &engine,
            &bob,
            "POST",
            &format!("/v1/review/{id}/label"),
            Some(label("supported", "yes")),
        )
        .await;
        assert_eq!(reply["progress"]["answered_today"], done);
    }
    let (_, spent) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
    assert!(spent["item"].is_null());
    assert_eq!(spent["progress"]["remaining"], 0);
    assert_eq!(spent["progress"]["budget"], 2);

    let (_, other) = call(&engine, &admin, "GET", "/v1/review/next", None).await;
    assert!(!other["item"].is_null(), "the budget is per reviewer");
}

#[tokio::test]
async fn a_claim_judged_inline_never_comes_back_to_that_user_as_a_blind_item() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let alice = key(&engine, "alice", Role::Editor);
    let bob = key(&engine, "bob", Role::Editor);
    let first = seed(&engine, "t1", CLAIM, Seeded::default());
    let second = seed(&engine, "t2", CLAIM, Seeded::default());
    let (status, _) = call(
        &engine,
        &alice,
        "POST",
        &format!("/v1/claims/{}/judgements", first.id),
        Some(json!({ "stance": "confirm" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (_, mine) = call(&engine, &alice, "GET", "/v1/review/next", None).await;
    let id = mine["item"]["id"].as_str().unwrap().to_string();
    let row = engine.store.review_item(&id).unwrap().unwrap();
    assert_eq!(row.claim_id, second.id);
    call(
        &engine,
        &alice,
        "POST",
        &format!("/v1/review/{id}/label"),
        Some(label("supported", "yes")),
    )
    .await;
    let (_, none) = call(&engine, &alice, "GET", "/v1/review/next", None).await;
    assert!(none["item"].is_null(), "both claims are now alice's own");

    let mut claims = BTreeSet::new();
    for _ in 0..2 {
        let (_, next) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
        let id = next["item"]["id"].as_str().unwrap().to_string();
        claims.insert(engine.store.review_item(&id).unwrap().unwrap().claim_id);
        call(
            &engine,
            &bob,
            "POST",
            &format!("/v1/review/{id}/label"),
            Some(label("supported", "yes")),
        )
        .await;
    }
    assert_eq!(claims, BTreeSet::from([first.id, second.id]));
}

#[tokio::test]
async fn audit_comes_before_active_which_comes_before_nominated() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let alice = key(&engine, "alice", Role::Editor);
    let bob = key(&engine, "bob", Role::Editor);
    let nominated = seed(&engine, "n", CLAIM, quiet());
    let active = seed(
        &engine,
        "a",
        CLAIM,
        Seeded {
            sampling: Sampling {
                audit_p: 0.0,
                beta: 100.0,
                ..Sampling::default()
            },
            ..Seeded::default()
        },
    );
    let audit = seed(&engine, "u", CLAIM, Seeded::default());
    call(
        &engine,
        &alice,
        "POST",
        &format!("/v1/claims/{}/judgements", nominated.id),
        Some(json!({ "stance": "dispute", "reason": "other" })),
    )
    .await;

    let mut order = Vec::new();
    for _ in 0..3 {
        let (_, next) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
        let id = next["item"]["id"].as_str().unwrap().to_string();
        let row = engine.store.review_item(&id).unwrap().unwrap();
        order.push((row.claim_id.clone(), row.stream));
        call(
            &engine,
            &bob,
            "POST",
            &format!("/v1/review/{id}/label"),
            Some(label("supported", "yes")),
        )
        .await;
    }
    assert_eq!(
        order,
        vec![
            (audit.id, LabelStream::Audit),
            (active.id, LabelStream::Active),
            (nominated.id, LabelStream::Nominated),
        ]
    );
}

#[tokio::test]
async fn an_open_item_is_served_again_until_it_is_labelled_once() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let bob = key(&engine, "bob", Role::Editor);
    let carol = key(&engine, "carol", Role::Editor);
    seed(&engine, "t1", CLAIM, Seeded::default());
    seed(&engine, "t2", CLAIM, Seeded::default());

    let (_, a) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
    let (_, b) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
    assert_eq!(a["item"], b["item"]);
    let id = a["item"]["id"].as_str().unwrap().to_string();

    let (status, _) = call(
        &engine,
        &carol,
        "POST",
        &format!("/v1/review/{id}/label"),
        Some(label("supported", "yes")),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "an item belongs to the reviewer it was served to"
    );
    let outside = json!({ "label": "supported", "evidence_shown": "yes", "span": { "source": "s1", "start": 0, "end": 99999 } });
    let (status, _) = call(
        &engine,
        &bob,
        "POST",
        &format!("/v1/review/{id}/label"),
        Some(outside),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let unknown = json!({ "label": "supported", "evidence_shown": "yes", "span": { "source": "zz", "start": 0, "end": 3 } });
    let (status, _) = call(
        &engine,
        &bob,
        "POST",
        &format!("/v1/review/{id}/label"),
        Some(unknown),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &engine,
        &bob,
        "POST",
        &format!("/v1/review/{id}/label"),
        Some(label("supported", "yes")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &engine,
        &bob,
        "POST",
        &format!("/v1/review/{id}/label"),
        Some(label("supported", "yes")),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &engine,
        &bob,
        "POST",
        "/v1/review/nope/label",
        Some(label("supported", "yes")),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &engine,
        &bob,
        "POST",
        &format!("/v1/review/{id}/label"),
        Some(json!({ "label": "supported" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn inline_judgements_are_validated_listed_and_not_repeated() {
    let dir = tempfile::tempdir().unwrap();
    let engine = build(dir.path(), plain(0.0, 10), Sampling::default());
    let alice = key(&engine, "alice", Role::Editor);
    let reader = key(&engine, "reader", Role::Reader);
    let claim = seed(&engine, "t1", CLAIM, quiet());
    let uri = format!("/v1/claims/{}/judgements", claim.id);

    let (status, _) = call(
        &engine,
        &alice,
        "POST",
        "/v1/claims/missing/judgements",
        Some(json!({ "stance": "confirm" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &engine,
        &reader,
        "POST",
        &uri,
        Some(json!({ "stance": "confirm" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(
        engine
            .store
            .labeller_by_principal(&principal(&engine, "reader"))
            .unwrap()
            .is_none()
    );
    let (status, _) = call(
        &engine,
        &alice,
        "POST",
        &uri,
        Some(json!({ "stance": "confirm", "reason": "other" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &engine,
        &alice,
        "POST",
        &uri,
        Some(json!({ "stance": "dispute", "reason": "bogus" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(
        &engine,
        &alice,
        "POST",
        &uri,
        Some(json!({ "stance": "dispute", "span": { "source": "s1", "start": 5, "end": 5 } })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (_, before) = call(&engine, &alice, "GET", "/v1/traces/t1/claims", None).await;
    assert_eq!(before[0]["id"], claim.id);
    assert!(before[0]["stance"].is_null());

    let body = json!({ "stance": "dispute", "reason": "missing_evidence", "span": { "source": "s1", "start": 2, "end": 9 } });
    let (status, _) = call(&engine, &alice, "POST", &uri, Some(body.clone())).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = call(&engine, &alice, "POST", &uri, Some(body)).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (_, after) = call(&engine, &alice, "GET", "/v1/traces/t1/claims", None).await;
    assert_eq!(after[0]["stance"], "dispute");
    assert_eq!(after[0]["reason"], "missing_evidence");
    let judged = engine.store.judgements_for_claim(&claim.id).unwrap();
    assert_eq!(judged[0].span.as_ref().unwrap()["end"], 9);
    assert_eq!(judged[0].shown["verdict"], "supported");
    let raised = engine.store.claim(&claim.id).unwrap().unwrap();
    assert_eq!(
        raised.active_p,
        engine
            .config
            .sampling
            .active_probability(&lumen_store::Priority {
                dispute: true,
                ..Default::default()
            })
    );
}

#[tokio::test]
async fn review_needs_the_editor_role() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let reader = key(&engine, "reader", Role::Reader);
    seed(&engine, "t1", CLAIM, Seeded::default());
    let (status, _) = call(&engine, &reader, "GET", "/v1/review/next", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_openapi_document_lists_the_review_routes() {
    let spec: Value = serde_json::from_str(&lumen_server::api::openapi_json()).unwrap();
    for path in [
        "/v1/claims/{id}/judgements",
        "/v1/review/next",
        "/v1/review/{item}/label",
        "/v1/review/settings",
        "/v1/traces/{id}/claims",
    ] {
        assert!(spec["paths"][path].is_object(), "{path}");
    }
    assert!(spec["components"]["schemas"]["ReviewItem"]["properties"]["verdict"].is_null());
    assert!(spec["components"]["schemas"]["ReviewItem"]["properties"]["score"].is_null());
}

#[tokio::test]
async fn a_proxied_claim_is_disputed_inline_and_reaches_the_blind_queue() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let alice = key(&engine, "alice", Role::Editor);
    let bob = key(&engine, "bob", Role::Editor);
    let claim = seed(
        &engine,
        "proxied",
        CLAIM,
        Seeded {
            origin: "proxy",
            ..quiet()
        },
    );
    assert_eq!(
        engine.store.trace("proxied").unwrap().unwrap().origin,
        "proxy"
    );

    let (status, refs) = call(&engine, &alice, "GET", "/v1/traces/proxied/claims", None).await;
    assert_eq!(status, StatusCode::OK, "{refs}");
    assert_eq!(refs[0]["id"], claim.id);

    let (status, result) = call(
        &engine,
        &alice,
        "POST",
        &format!("/v1/claims/{}/judgements", claim.id),
        Some(json!({ "stance": "dispute", "reason": "wrong_source" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{result}");
    assert_eq!(result["queued"], true);

    let (_, next) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
    assert_eq!(next["item"]["claim"], CLAIM);
    assert_eq!(next["item"]["sources"][0]["text"], SOURCE);
}

async fn band_run() -> ([u32; 3], [u32; 3]) {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.5, 200));
    let bob = key(&engine, "bob", Role::Editor);
    engine
        .store
        .register_labeller("fixed-labeller", &principal(&engine, "bob"))
        .unwrap();
    let real = |score: f64| Seeded {
        verdict: "unsupported",
        score,
        ..Seeded::default()
    };
    let base = |score: f64| Seeded { score, ..quiet() };
    let mix = [(0.05, 12), (0.25, 12), (0.45, 24)];
    for (score, n) in mix {
        for i in 0..n {
            seed(&engine, &format!("r{score}-{i}"), CLAIM, real(score));
        }
    }
    for (score, n) in [(0.97, 40), (0.80, 40), (0.58, 40)] {
        for i in 0..n {
            seed(&engine, &format!("b{score}-{i}"), CLAIM, base(score));
        }
    }
    let mut controls = [0_u32; 3];
    let mut reals = [0_u32; 3];
    for _ in 0..90 {
        let (_, next) = call(&engine, &bob, "GET", "/v1/review/next", None).await;
        let Some(id) = next["item"]["id"].as_str().map(str::to_string) else {
            break;
        };
        let row = engine.store.review_item(&id).unwrap().unwrap();
        let band = usize::from(
            row.difficulty_band
                .expect("every served row carries a band"),
        );
        if row.is_control() {
            controls[band] += 1;
        } else {
            reals[band] += 1;
        }
        let (status, _) = call(
            &engine,
            &bob,
            "POST",
            &format!("/v1/review/{id}/label"),
            Some(label("supported", "yes")),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }
    (reals, controls)
}

#[tokio::test]
async fn controls_are_planted_in_the_same_score_bands_as_the_queue_and_the_band_is_stored() {
    let (reals, controls) = band_run().await;
    assert_eq!(band_run().await, (reals, controls), "same ids, same counts");
    let total = |h: &[u32; 3]| f64::from(h.iter().sum::<u32>());
    assert!(
        total(&reals) >= 40.0 && total(&controls) >= 30.0,
        "{reals:?} {controls:?}"
    );
    for k in 0..3 {
        let real_share = f64::from(reals[k]) / total(&reals);
        let control_share = f64::from(controls[k]) / total(&controls);
        assert!(
            (real_share - control_share).abs() < 0.15,
            "band {k}: real {reals:?} controls {controls:?}"
        );
    }
    assert!(controls[2] > controls[0], "{controls:?}");
}

#[tokio::test]
async fn only_an_admin_reads_the_learning_state() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let admin = key(&engine, "root", Role::Admin);
    let bob = key(&engine, "bob", Role::Editor);
    seed(&engine, "t0", CLAIM, Seeded::default());

    let (status, _) = call(&engine, &bob, "GET", "/v1/learn", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(&engine, &bob, "GET", "/v1/learn/artefacts", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, learn) = call(&engine, &admin, "GET", "/v1/learn", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(learn["alpha"], 0.05);
    let scope = &learn["scopes"][0];
    assert_eq!(scope["cut"], scope["global_cut"]);
    assert_eq!(scope["audit_labels"], 0);
    let (status, stored) = call(&engine, &admin, "GET", "/v1/learn/artefacts", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stored["artefacts"], json!([]));
    assert_eq!(stored["events"], json!([]));
}

#[tokio::test]
async fn consolidation_runs_where_no_lock_file_can_be_made() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("owners"), "").unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let done = lumen_server::consolidate::run(engine.clone(), &|| Some("low"))
        .await
        .unwrap();
    assert!(done.is_some());
}

#[tokio::test]
async fn consolidation_stops_under_memory_pressure_and_runs_alone() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let stopped = lumen_server::consolidate::run(engine.clone(), &|| Some("low"))
        .await
        .unwrap()
        .unwrap();
    assert!(!stopped.steps.is_empty());
    assert!(stopped.steps.iter().all(|s| s.status == "stopped"));
    let done = lumen_server::consolidate::run(engine.clone(), &|| None)
        .await
        .unwrap()
        .unwrap();
    assert!(
        done.steps.iter().all(|s| s.status != "failed"),
        "{:?}",
        done.steps
    );
    let events = engine.store.learn_events(Some("deployment"), 10).unwrap();
    assert_eq!(
        events.iter().filter(|e| e.kind == "consolidation").count(),
        2
    );
    let names: Vec<&str> = done.steps.iter().map(|s| s.name.as_str()).collect();
    let design = [
        "labels",
        "calibration",
        "replay",
        "rerank",
        "contradictions",
        "probes",
        "gates",
    ];
    let kept: Vec<&str> = names
        .iter()
        .copied()
        .filter(|n| design.contains(n))
        .collect();
    assert_eq!(kept, design, "{names:?}");
}

fn project(engine: &Engine, name: &str) -> String {
    let new = lumen_store::NewProject {
        name: name.into(),
        ..Default::default()
    };
    engine
        .store
        .create_project(lumen_store::LOCAL_WORKSPACE, &new, "erin")
        .unwrap()
        .id
}

fn looked_at(engine: &Engine, project: &str) -> usize {
    engine
        .store
        .learn_events(Some(&lumen_store::project_scope(project)), 10)
        .unwrap()
        .len()
}

#[tokio::test]
async fn a_run_keeps_one_row_for_each_open_project() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let made = project(&engine, "other");
    for _ in 0..2 {
        let report = lumen_server::consolidate::run(engine.clone(), &|| None)
            .await
            .unwrap()
            .unwrap();
        let step = report.steps.iter().find(|s| s.name == "projects").unwrap();
        assert_eq!(step.status, "done", "{}", step.detail);
    }
    assert_eq!(looked_at(&engine, &made), 1);
    assert_eq!(looked_at(&engine, lumen_store::DEFAULT_PROJECT), 1);
}

#[tokio::test]
async fn a_run_that_must_stop_looks_at_no_further_project() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let made = project(&engine, "other");
    let halt = || {
        let looked = looked_at(&engine, &made) + looked_at(&engine, lumen_store::DEFAULT_PROJECT);
        (looked > 0).then_some("a request arrived")
    };
    lumen_server::consolidate::run(engine.clone(), &halt)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        looked_at(&engine, &made) + looked_at(&engine, lumen_store::DEFAULT_PROJECT),
        1
    );
}

#[tokio::test]
async fn a_project_deleted_while_a_run_goes_gets_no_row() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let made = project(&engine, "other");
    let halt = || {
        if looked_at(&engine, lumen_store::DEFAULT_PROJECT) > 0 || looked_at(&engine, &made) > 0 {
            let _ = engine
                .store
                .delete_project(lumen_store::LOCAL_WORKSPACE, &made);
        }
        None
    };
    lumen_server::consolidate::run(engine.clone(), &halt)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(looked_at(&engine, &made), 0);
}

struct Laptop {
    battery: AtomicBool,
    free_mb: AtomicU64,
    input_idle_ms: AtomicU64,
    awake_ms: AtomicU64,
}

impl Default for Laptop {
    fn default() -> Self {
        Self {
            battery: AtomicBool::new(false),
            free_mb: AtomicU64::new(u64::MAX),
            input_idle_ms: AtomicU64::new(u64::MAX),
            awake_ms: AtomicU64::new(0),
        }
    }
}

impl Machine for Laptop {
    fn on_battery(&self) -> bool {
        self.battery.load(Ordering::Relaxed)
    }

    fn free_mb(&self) -> Option<u64> {
        Some(self.free_mb.load(Ordering::Relaxed))
    }

    fn input_idle_ms(&self) -> Option<u64> {
        Some(self.input_idle_ms.load(Ordering::Relaxed))
    }

    fn awake_ms(&self) -> Option<u64> {
        Some(self.awake_ms.load(Ordering::Relaxed))
    }
}

fn stops_for(
    occasion: Occasion,
    after_ms: i64,
    change: fn(&Engine, &Laptop),
) -> Option<&'static str> {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let laptop = Laptop::default();
    let began = lumen_core::now_ms();
    let watch = Watch::new(&engine, &laptop, occasion, began);
    assert_eq!(watch.reason_to_stop(began), None);
    change(&engine, &laptop);
    watch.reason_to_stop(began + after_ms)
}

#[test]
fn a_run_stops_when_the_server_stops() {
    let reason = stops_for(Occasion::Night, 0, |engine, _| engine.background.stop());
    assert_eq!(reason, Some("the server stops"));
}

#[test]
fn a_run_stops_when_background_work_is_paused() {
    let reason = stops_for(Occasion::Night, 0, |engine, _| {
        engine.pause_background().unwrap();
    });
    assert_eq!(reason, Some("paused"));
}

#[test]
fn a_run_stops_when_a_request_arrives() {
    let reason = stops_for(Occasion::Night, 0, |engine, _| {
        engine
            .last_request
            .store(lumen_core::now_ms() + 1000, Ordering::Relaxed);
    });
    assert_eq!(reason, Some("a request arrived"));
}

#[test]
fn a_catch_up_run_stops_when_the_user_comes_back() {
    let typed = |_: &Engine, laptop: &Laptop| laptop.input_idle_ms.store(500, Ordering::Relaxed);
    assert_eq!(
        stops_for(Occasion::CatchUp, 60_000, typed),
        Some("the keyboard or mouse is in use")
    );
    assert_eq!(stops_for(Occasion::Night, 60_000, typed), None);
}

fn start_agent_task(engine: &Engine) {
    let conversation = engine
        .store
        .create_conversation(
            lumen_store::LOCAL_WORKSPACE,
            lumen_store::DEFAULT_PROJECT,
            "Task",
            "owner",
        )
        .unwrap();
    engine
        .store
        .start_agent_task(
            lumen_store::LOCAL_WORKSPACE,
            &lumen_store::NewAgentTask {
                conversation_id: conversation.id,
                request_id: "r1".into(),
                connection_id: "c".into(),
                model: "m".into(),
                folder: None,
                repository_id: None,
                text: "Sort the files".into(),
                limits: lumen_store::AgentTaskLimits::default(),
            },
            "owner",
            8,
        )
        .unwrap();
}

#[test]
fn a_run_stops_when_an_agent_task_starts() {
    let reason = stops_for(Occasion::Night, 0, |engine, _| start_agent_task(engine));
    assert_eq!(reason, Some("a task is running"));
}

#[test]
fn no_run_starts_beside_a_running_scheduled_run() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let store = &engine.store;
    let weekly = lumen_store::NewSchedule {
        instruction: "sum up the week".into(),
        provider: "local".into(),
        repeats: lumen_store::Repeats::Weekly,
        time_zone: "Europe/Belgrade".into(),
        starts_at: 1_000,
        max_minutes: 1,
        max_steps: 10,
    };
    let added = store
        .add_schedule(
            lumen_store::LOCAL_WORKSPACE,
            lumen_store::DEFAULT_PROJECT,
            &weekly,
            "owner",
        )
        .unwrap();
    store
        .enable_schedule(lumen_store::LOCAL_WORKSPACE, &added.id, 1_000)
        .unwrap();
    let now = lumen_core::now_ms();
    let due = store
        .due_schedules(lumen_store::LOCAL_WORKSPACE, now)
        .unwrap()
        .remove(0);
    assert!(
        store
            .claim_schedule(lumen_store::LOCAL_WORKSPACE, &due, None, now)
            .unwrap()
    );
    let laptop = Laptop::default();
    for occasion in [Occasion::Night, Occasion::CatchUp] {
        let watch = Watch::new(&engine, &laptop, occasion, now);
        assert_eq!(watch.reason_to_stop(now), Some("a task is running"));
    }
}

#[test]
fn a_run_stops_on_battery() {
    let reason = stops_for(Occasion::Night, 0, |_, laptop| {
        laptop.battery.store(true, Ordering::Relaxed);
    });
    assert_eq!(reason, Some("the computer runs on battery"));
}

#[test]
fn a_run_stops_when_memory_is_low() {
    let reason = stops_for(Occasion::Night, 0, |_, laptop| {
        laptop.free_mb.store(0, Ordering::Relaxed);
    });
    assert_eq!(reason, Some("too little free memory"));
}

#[test]
fn a_run_stops_after_the_computer_slept() {
    let ten_minutes = 10 * 60_000;
    let slept = stops_for(Occasion::Night, ten_minutes, |_, laptop| {
        laptop.awake_ms.store(1000, Ordering::Relaxed);
    });
    assert_eq!(slept, Some("the computer slept"));
    let worked = stops_for(Occasion::Night, ten_minutes, |_, laptop| {
        laptop.awake_ms.store(10 * 60_000, Ordering::Relaxed);
    });
    assert_eq!(worked, None);
}

#[tokio::test]
async fn a_stopped_run_says_why_and_is_not_complete() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let asked = AtomicBool::new(false);
    let halt = || asked.swap(true, Ordering::Relaxed).then_some("paused");
    let report = lumen_server::consolidate::run(engine.clone(), &halt)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(report.steps[0].status, "done");
    assert!(
        report.steps[1..]
            .iter()
            .all(|s| s.status == "stopped" && s.detail == "paused")
    );
    let events = engine.store.learn_events(Some("deployment"), 10).unwrap();
    let history = History::of(events.iter().filter(|e| e.kind == "consolidation"));
    assert_eq!(history.complete, None);
    assert!(history.stopped.is_some());
}

#[tokio::test]
async fn a_second_process_cannot_start_a_consolidation_while_one_holds_the_lease() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path(), plain(0.0, 10));
    let now = lumen_core::now_ms();
    assert!(
        engine
            .store
            .try_lease("consolidation", "other process", now, 60_000)
            .unwrap()
    );
    assert!(
        lumen_server::consolidate::run(engine.clone(), &|| None)
            .await
            .unwrap()
            .is_none()
    );
    engine
        .store
        .release_lease("consolidation", "other process")
        .unwrap();
    let (job, _) = engine.store.create_job("ingest", None, None).unwrap();
    engine
        .store
        .update_job(&job.id, "running", 0.1, None)
        .unwrap();
    assert!(
        lumen_server::consolidate::run(engine.clone(), &|| None)
            .await
            .unwrap()
            .is_none()
    );
    engine.store.update_job(&job.id, "done", 1.0, None).unwrap();
    assert!(
        lumen_server::consolidate::run(engine.clone(), &|| None)
            .await
            .unwrap()
            .is_some()
    );
}

#[test]
fn health_checks_and_the_learning_panel_do_not_count_as_use() {
    let wakes = lumen_server::api::wakes;
    assert!(!wakes(&Method::GET, "/health"));
    assert!(!wakes(&Method::GET, "/metrics"));
    assert!(!wakes(&Method::GET, "/v1/learn"));
    assert!(!wakes(&Method::GET, "/v1/events"));
    assert!(!wakes(&Method::GET, "/v1/jobs"));
    assert!(wakes(&Method::GET, "/v1/jobs/j1"));
    assert!(wakes(&Method::POST, "/v1/query"));
}

const POLLING_FILES: [(&str, usize); 4] = [
    ("api/agent.ts", 1),
    ("api/conversations.ts", 1),
    ("api/queries.ts", 5),
    ("lib/use-attachments.ts", 1),
];

const POLLED_UNATTENDED: [&str; 6] = [
    "/health",
    "/v1/jobs",
    "/v1/actions",
    "/v1/sources",
    "/v1/traces/t1/claims",
    "/v1/conversations/c1/agent-tasks",
];

const POLLED_UNTIL_THE_USERS_WORK_ENDS: [&str; 2] =
    ["/v1/conversations/c1/messages", "/v1/jobs/j1"];

fn polling_files(root: &Path, dir: &Path, found: &mut Vec<(String, usize)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            polling_files(root, &path, found);
        } else if !name.contains(".test.") {
            let polls = std::fs::read_to_string(&path)
                .unwrap_or_default()
                .matches("refetchInterval")
                .count();
            if polls > 0 {
                let relative = path.strip_prefix(root).unwrap().to_string_lossy();
                found.push((relative.replace('\\', "/"), polls));
            }
        }
    }
}

#[test]
fn every_path_the_web_app_polls_is_known() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src");
    let mut found = Vec::new();
    polling_files(&root, &root, &mut found);
    found.sort();
    let known: Vec<(String, usize)> = POLLING_FILES
        .iter()
        .map(|(file, polls)| (file.to_string(), *polls))
        .collect();
    assert_eq!(
        found, known,
        "a poll was added or removed: decide here whether its path counts as use"
    );
    for path in POLLED_UNATTENDED {
        assert!(!lumen_server::api::wakes(&Method::GET, path), "{path}");
    }
    for path in POLLED_UNTIL_THE_USERS_WORK_ENDS {
        assert!(lumen_server::api::wakes(&Method::GET, path), "{path}");
    }
}

#[test]
fn answering_and_changing_count_as_use() {
    let wakes = lumen_server::api::wakes;
    assert!(wakes(&Method::POST, "/v1/actions/a1/answer"));
    assert!(wakes(&Method::GET, "/v1/actions/a1"));
    assert!(wakes(&Method::POST, "/v1/sources"));
    assert!(wakes(&Method::GET, "/v1/traces/t1"));
}

fn displaying(dir: &Path, display_probability: bool) -> Arc<Engine> {
    build_with(
        dir,
        plain(0.0, 10),
        Sampling::default(),
        ConsolidationConfig {
            display_probability,
            ..ConsolidationConfig::default()
        },
    )
}

fn collection(engine: &Engine) -> String {
    engine
        .store
        .create_collection("c", lumen_core::types::LlmPolicy::LocalOnly)
        .unwrap()
        .id
}

fn collected(engine: &Engine, c: &str, name: &str, verdict: &str, score: f64) -> ClaimRecord {
    let mut record = seed(engine, &format!("seed-{name}"), CLAIM, quiet());
    let mut traced = trace(name);
    traced.collection_id = Some(c.into());
    traced.shown_answer = Some(CLAIM.into());
    record = ClaimRecord::new(
        ClaimDraft {
            trace_id: name.to_string(),
            collection_id: Some(c.into()),
            sentence_index: 0,
            claim_text: record.claim_text,
            evidence: record.evidence,
            verdict: verdict.into(),
            score,
            scores: json!({ "fast": { "verdict": verdict, "score": score, "cut": 0.5 } }),
            model_id: "embedder:e;verifier:onnx@sha256:abc".into(),
            backend: "onnx".into(),
            probability: score,
            disagreement: false,
            created_at: 1_000,
        },
        &Sampling::default(),
    );
    engine
        .store
        .insert_trace_with_claims(&traced, std::slice::from_ref(&record))
        .unwrap();
    record
}

fn keep_fit(engine: &Engine, c: &str, alpha: f64, beta: f64, decision: &str) {
    let payload = json!({
        "alpha": alpha, "beta": beta, "backend": "onnx", "verifier": "verifier:onnx@sha256:abc",
        "since": null, "look": 50, "labels": 50, "answers": 50, "decision": decision,
        "gain": 0.1, "gain_lower": 0.05, "reliability": [], "fitted_at": 7
    });
    engine
        .store
        .promote_artefact(
            &lumen_store::NewArtefact {
                kind: lumen_store::DISPLAY,
                scope: &format!("collection:{c}"),
                base_model: "lumen-verify",
                train_labels_hash: "h",
                payload,
                gate_report: None,
            },
            7,
        )
        .unwrap();
}

async fn detail(engine: &Arc<Engine>, key: &str, name: &str) -> (Value, Option<Value>) {
    let uri = format!("/v1/traces/{name}");
    let (status, mut body) = call(engine, key, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let row = body["claim_rows"][0].as_object_mut().unwrap();
    let calibrated = row.remove("calibrated");
    (body, calibrated)
}

#[tokio::test]
async fn the_chance_supported_is_added_on_reading_and_changes_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let on = displaying(dir.path(), true);
    let admin = key(&on, "root", Role::Admin);
    let c = collection(&on);
    let low = collected(&on, &c, "low", "unsupported", 0.3);
    collected(&on, &c, "guarded", "contradicted", 0.9);

    let (plain_low, waiting) = detail(&on, &admin, "low").await;
    let (plain_guarded, hidden) = detail(&on, &admin, "guarded").await;
    assert_eq!(waiting, Some(json!({ "state": "not_enough_labels" })));
    assert_eq!(hidden, Some(json!({ "state": "hidden" })));
    let (_, learn) = call(&on, &admin, "GET", "/v1/learn", None).await;

    for (alpha, beta, percent) in [(1.0, 0.0, 30), (1.0, 2.0, 76), (-40.0, 9.0, 99)] {
        keep_fit(&on, &c, alpha, beta, "shown");
        let (body, calibrated) = detail(&on, &admin, "low").await;
        assert_eq!(body, plain_low);
        assert_eq!(
            calibrated,
            Some(json!({ "state": "shown", "percent": percent }))
        );
        let (body, calibrated) = detail(&on, &admin, "guarded").await;
        assert_eq!(body, plain_guarded);
        assert_eq!(calibrated, Some(json!({ "state": "hidden" })));
        assert_eq!(on.store.claim(&low.id).unwrap().unwrap(), low);
        let later = collected(&on, &c, &format!("later-{beta}"), "unsupported", 0.3);
        let later = on.store.claim(&later.id).unwrap().unwrap();
        assert_eq!(
            (later.audit_p, later.active_p, later.verdict),
            (low.audit_p, low.active_p, low.verdict.clone())
        );
        let (_, now) = call(&on, &admin, "GET", "/v1/learn", None).await;
        for (was, is) in learn["scopes"]
            .as_array()
            .unwrap()
            .iter()
            .zip(now["scopes"].as_array().unwrap())
        {
            assert_eq!(was["cut"], is["cut"]);
            assert_eq!(was["certified_cut"], is["certified_cut"]);
        }
    }
    keep_fit(&on, &c, 1.0, 0.0, "no_proven_gain");
    let (_, refused) = detail(&on, &admin, "low").await;
    assert_eq!(refused, Some(json!({ "state": "hidden" })));
    let (_, learn) = call(&on, &admin, "GET", "/v1/learn", None).await;
    let display = &learn["scopes"][0]["display"];
    assert_eq!(display["shown"], false, "{learn}");
    assert_eq!(display["reason"], "no_proven_gain");
    assert_eq!(display["fitted_at"], 7);
}

#[tokio::test]
async fn no_chance_supported_appears_while_the_switch_is_off() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!ConsolidationConfig::default().display_probability);
    let off = displaying(dir.path(), false);
    let admin = key(&off, "root", Role::Admin);
    let c = collection(&off);
    collected(&off, &c, "low", "unsupported", 0.3);
    keep_fit(&off, &c, 1.0, 0.0, "shown");
    assert_eq!(detail(&off, &admin, "low").await.1, None);
    let (_, learn) = call(&off, &admin, "GET", "/v1/learn", None).await;
    assert_eq!(
        learn["scopes"][0]["scope"],
        format!("collection:{c}"),
        "{learn}"
    );
    assert!(learn["scopes"][0].get("display").is_none(), "{learn}");
}

#[tokio::test]
async fn the_artefact_list_leaves_out_the_displayed_chance_while_the_switch_is_off() {
    for (switch, listed) in [
        (false, vec!["alarm"]),
        (true, vec!["alarm", "display_restored", "display_withdrawn"]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let engine = displaying(dir.path(), switch);
        let admin = key(&engine, "root", Role::Admin);
        let c = collection(&engine);
        keep_fit(&engine, &c, 1.0, 0.0, "shown");
        engine
            .store
            .promote_artefact(
                &lumen_store::NewArtefact {
                    kind: lumen_store::THRESHOLD,
                    scope: &format!("collection:{c}"),
                    base_model: "lumen-verify",
                    train_labels_hash: "h",
                    payload: json!({ "cut": 0.6 }),
                    gate_report: None,
                },
                7,
            )
            .unwrap();
        for kind in ["alarm", "display_withdrawn", "display_restored"] {
            engine
                .store
                .record_event(&format!("collection:{c}"), kind, &json!({}), 8)
                .unwrap();
        }
        let (status, body) = call(&engine, &admin, "GET", "/v1/learn/artefacts", None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let kinds = |list: &str| {
            let mut found: Vec<&str> = body[list]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| entry["kind"].as_str().unwrap())
                .collect();
            found.sort_unstable();
            found
        };
        let artefacts = if switch {
            vec![lumen_store::DISPLAY, lumen_store::THRESHOLD]
        } else {
            vec![lumen_store::THRESHOLD]
        };
        assert_eq!(kinds("artefacts"), artefacts, "{body}");
        assert_eq!(kinds("events"), listed, "{body}");
    }
}

#[tokio::test]
async fn a_trace_without_a_collection_never_promises_a_chance_supported() {
    let dir = tempfile::tempdir().unwrap();
    let on = displaying(dir.path(), true);
    let admin = key(&on, "root", Role::Admin);
    let c = collection(&on);
    seed(&on, "loose", CLAIM, quiet());
    collected(&on, &c, "kept", "supported", 0.93);
    let hidden = Some(json!({ "state": "hidden" }));
    let waiting = Some(json!({ "state": "not_enough_labels" }));
    assert_eq!(detail(&on, &admin, "kept").await.1, waiting);
    assert_eq!(detail(&on, &admin, "loose").await.1, hidden);
    keep_fit(&on, &c, 1.0, 0.0, "shown");
    assert_eq!(detail(&on, &admin, "loose").await.1, hidden);
}
