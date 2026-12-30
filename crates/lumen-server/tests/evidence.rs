use std::path::Path;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use futures::StreamExt;
use lumen_core::config::PipelineConfig;
use lumen_core::events::StageTimings;
use lumen_core::types::{Collection, DocKind, LlmPolicy, SourceDoc, Verdict};
use lumen_llm::{ProviderConfig, ProviderKind};
use lumen_server::mock::MockOptions;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    CheckResult, CheckedBy, DEFAULT_PROJECT, EvidenceRole, LOCAL_WORKSPACE, MadeBy, NewMessage,
    NewOutput, NewVersion, Output, OutputKind, Part, Place, Role, Support, TraceRecord,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const DOCS: &[(&str, &str)] = &[
    (
        "ownership.md",
        "# Ownership\n\nOwnership is a set of rules that govern how a Rust program manages memory. Each value in Rust has an owner. There can only be one owner at a time. When the owner goes out of scope, the value will be dropped.\n\n## Moves\n\nAssigning a heap value to another variable moves it. After a move the original variable is no longer valid.",
    ),
    (
        "büro.md",
        "# Büro 🏠\n\n- The **main office** opens at 8 in the morning.\n- Visitors sign in at the [front desk](desk.md) before they enter.\n- The `archive` room is closed on Fridays.\n\n## Parcels 📦\n\nParcels for the office leave\nat noon every working day. Heavy parcels need a signature from the front desk.\n",
    ),
    (
        "prices.md",
        "# Prices\n\n| Plan | Price |\n| --- | --- |\n| Basic plan | 10 euros per month |\n| Team plan | 25 euros per month |\n\nThe basic plan includes two seats. The team plan includes ten seats and priority support.\n",
    ),
];

const QUESTIONS: &[&str] = &[
    "What happens when the owner goes out of scope?",
    "What is ownership in Rust?",
    "What does assigning a heap value to another variable do?",
    "When does the main office open?",
    "Where do visitors sign in before they enter?",
    "When is the archive room closed?",
    "When do parcels for the office leave?",
    "What do heavy parcels need?",
    "What does the basic plan include?",
    "What does the team plan include?",
];

async fn engine(dir: &Path) -> (Arc<Engine>, Collection) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
    let app = lumen_server::mock::router(MockOptions::default());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    let engine = Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: vec![ProviderConfig {
            name: "mock".into(),
            base_url,
            model: "lumen-mock".into(),
            api_key_env: None,
            local: Some(true),
            max_concurrency: 4,
            timeout_secs: 10,
            kind: ProviderKind::Openai,
            api_version: None,
            named_only: false,
            openai_effort: Default::default(),
            openai_address: None,
        }],
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 60_000,
        latency_budget_ms: 20_000,
        no_llm: false,
        verify_open: false,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling: Default::default(),
        capture_verify: true,
        retention_days: 90,
        review: Default::default(),
        consolidation: Default::default(),
    })
    .unwrap();
    let collection = engine
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
    for (uri, text) in DOCS {
        write(&engine, &collection, uri, text).await;
    }
    (engine, collection)
}

async fn write(engine: &Arc<Engine>, collection: &Collection, uri: &str, text: &str) {
    let doc = SourceDoc {
        uri: uri.into(),
        title: uri.into(),
        kind: DocKind::Markdown,
        language: None,
        text: text.into(),
    };
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(collection, vec![doc].into(), &pipeline, |_, _| {})
        .await
        .unwrap();
}

async fn ask(engine: &Arc<Engine>, question: &str) -> String {
    let request = Request::builder()
        .method("POST")
        .uri("/v1/query")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "collection": "docs", "query": question, "stream": true }).to_string(),
        ))
        .unwrap();
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    let id = String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l.strip_prefix("data:")?.trim()).ok())
        .find_map(|e| e["trace_id"].as_str().map(String::from))
        .unwrap();
    for _ in 0..400 {
        if engine.store.trace(&id).unwrap().is_some() {
            return id;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("answer {id} was not stored within 10 s");
}

#[tokio::test]
async fn every_supported_sentence_of_a_real_answer_is_linked_and_follows_its_document() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, collection) = engine(dir.path()).await;
    let store = &engine.store;
    let mut linked = Vec::new();
    for question in QUESTIONS {
        let id = ask(&engine, question).await;
        let trace = store.trace(&id).unwrap().unwrap();
        let claims = store.claims_for_trace(&id).unwrap();
        assert_eq!(claims.len(), trace.claims.len());
        for claim in claims {
            let shown = trace
                .claims
                .iter()
                .find(|c| c.sentence_index == claim.sentence_index)
                .unwrap();
            let places: Vec<_> = store
                .claim_places(LOCAL_WORKSPACE, &claim.id)
                .unwrap()
                .into_iter()
                .map(|p| (p.document_id, p.revision, p.start, p.end))
                .collect();
            let support = store.support(LOCAL_WORKSPACE, &claim.id).unwrap();
            if shown.verdict != Verdict::Supported {
                assert_eq!((support, places.len()), (Support::Unknown, 0), "{shown:?}");
                continue;
            }
            assert_eq!(support, Support::Supported, "{question} {shown:?}");
            let mut json: Vec<_> = shown
                .evidence
                .iter()
                .map(|e| (e.document_id.clone(), e.revision, e.start, e.end))
                .collect();
            json.sort();
            json.dedup();
            assert_eq!(places, json);
            linked.push(claim.id);
        }
    }
    assert!(linked.len() >= QUESTIONS.len() / 2, "{}", linked.len());

    for (uri, _) in DOCS {
        write(
            &engine,
            &collection,
            uri,
            "# Empty\n\nNothing is left here.\n",
        )
        .await;
    }
    for claim in linked {
        assert_eq!(
            store.support(LOCAL_WORKSPACE, &claim).unwrap(),
            Support::NeedsCheck
        );
    }
}

#[tokio::test]
async fn a_started_server_links_the_answers_of_an_older_version() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _) = engine(dir.path()).await;
    let store = &engine.store;
    let id = ask(&engine, QUESTIONS[0]).await;
    let trace = store.trace(&id).unwrap().unwrap();
    let claims = store.claims_for_trace(&id).unwrap();
    store.forget_trace(&id, 1).unwrap();
    store.insert_trace(&trace).unwrap();
    store.insert_claims(&claims).unwrap();
    let support = || store.support(LOCAL_WORKSPACE, &claims[0].id).unwrap();
    assert_eq!(support(), Support::Unknown);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = tokio::spawn(lumen_server::api::serve(
        engine.clone(),
        listener,
        std::future::pending(),
    ));
    for _ in 0..400 {
        if support() == Support::Supported {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    server.abort();
    assert_eq!(support(), Support::Supported);
}

fn key(engine: &Engine, name: &str, groups: &[&str]) -> String {
    let key = lumen_server::api::guard::generate_key();
    let hash = lumen_server::api::guard::hash_key(&key);
    let groups: Vec<String> = groups.iter().map(|g| g.to_string()).collect();
    engine
        .store
        .insert_api_key(name, &key[..12], &hash, &groups, Some(Role::Reader))
        .unwrap();
    key
}

async fn open(engine: &Arc<Engine>, key: Option<&str>, uri: &str) -> axum::response::Response {
    let mut request = Request::get(uri);
    if let Some(key) = key {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    lumen_server::api::router(engine.clone())
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn lineage(engine: &Arc<Engine>, key: Option<&str>, id: &str) -> (StatusCode, Value) {
    let response = open(engine, key, &format!("/v1/answers/{id}/lineage")).await;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn sentences(engine: &Arc<Engine>, id: &str) -> Vec<Value> {
    let (status, body) = lineage(engine, None, id).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["answer_id"], id);
    body["sentences"].as_array().unwrap().clone()
}

fn stored(engine: &Engine, collection: &str, id: &str, uri: &str, quotes: &[&str]) -> Vec<String> {
    saved(engine, collection, id, uri, quotes, None)
}

fn saved(
    engine: &Engine,
    collection: &str,
    id: &str,
    uri: &str,
    quotes: &[&str],
    message: Option<&str>,
) -> Vec<String> {
    let documents = engine.store.documents(collection).unwrap();
    let document = documents.iter().find(|d| d.uri == uri).unwrap();
    let text = engine.store.document_text(&document.id).unwrap().unwrap();
    let mut claims: Vec<Value> = quotes
        .iter()
        .enumerate()
        .map(|(i, quote)| {
            let start = text[..text.find(quote).unwrap()].chars().count();
            json!({ "sentence_index": i, "sentence": format!("{quote} [S1]"), "start": 0, "end": 1,
                "cited": ["S1"], "verdict": "supported", "score": 1.0,
                "evidence": [{ "source_tag": "S1", "document_id": document.id, "revision": document.revision,
                    "start": start, "end": start + quote.chars().count(), "text": quote, "score": 1.0 }] })
        })
        .collect();
    claims.push(
        json!({ "sentence_index": quotes.len(), "sentence": "Nobody knows this.", "start": 0,
        "end": 1, "cited": [], "verdict": "unsupported", "score": 0.0, "evidence": [] }),
    );
    let trace: TraceRecord = serde_json::from_value(json!({
        "id": id, "collection_id": collection, "index_id": null, "kind": "answer", "origin": "api",
        "query": "why?", "answer": "because", "timings": StageTimings::default(), "confidence": null,
        "coverage": null, "top_score": null, "generator": null, "abstained": false, "status": "verified",
        "abstain": null, "shown_answer": null, "hits": [], "sources": [], "claims": claims, "created_at": 1
    }))
    .unwrap();
    let records = lumen_server::capture::answer_claims(
        &trace,
        "lexical",
        "verifier:lexical",
        &Default::default(),
        &Default::default(),
    );
    match message {
        Some(message) => engine.store.insert_answer_trace(&trace, &records, message),
        None => engine.store.insert_trace_with_claims(&trace, &records),
    }
    .unwrap();
    records.into_iter().map(|c| c.id).collect()
}

const SEATS: &str = "The basic plan includes two seats.";
const SUPPORT: &str = "The team plan includes ten seats and priority support.";

fn second_check() -> CheckedBy {
    CheckedBy {
        checker_id: "second".into(),
        calibration_id: None,
    }
}

#[tokio::test]
async fn the_lineage_shows_what_a_sentence_rested_on_and_what_is_there_now() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path()).await;
    let store = &engine.store;
    let claims = stored(&engine, &docs.id, "a1", "prices.md", &[SEATS, SUPPORT]);
    let before = sentences(&engine, "a1").await;
    assert_eq!(before.len(), 3);
    assert_eq!(before[0]["sentence"], format!("{SEATS} [S1]"));
    assert_eq!(
        (&before[0]["state"], &before[0]["reason"]),
        (&json!("live"), &json!("checked"))
    );
    let place = &before[0]["places"][0];
    assert_eq!(
        (&place["uri"], &place["text"], &place["current"]["text"]),
        (&json!("prices.md"), &json!(SEATS), &json!(SEATS))
    );
    assert_eq!(
        (
            &before[2]["state"],
            &before[2]["reason"],
            &before[2]["places"]
        ),
        (&json!("unknown"), &Value::Null, &json!([]))
    );

    let changed = DOCS[2].1.replace("two seats", "three seats");
    write(&engine, &docs, "prices.md", &changed).await;
    let after = sentences(&engine, "a1").await;
    assert_eq!(
        (&after[0]["state"], &after[0]["reason"]),
        (&json!("dirty"), &json!("place_changed"))
    );
    let place = &after[0]["places"][0];
    assert_eq!(
        (&place["revision"], &place["text"]),
        (&json!(1), &json!(SEATS))
    );
    assert_eq!(place["current"]["revision"], 2);
    let now = place["current"]["text"].as_str().unwrap();
    assert!(now.contains("three seats"), "{now}");
    assert_eq!(after[1]["state"], "live");
    assert_eq!(after[1]["places"][0]["revision"], 2);

    let event = store
        .verdict(LOCAL_WORKSPACE, &claims[0])
        .unwrap()
        .unwrap()
        .last_event;
    store
        .finish_check(
            LOCAL_WORKSPACE,
            &claims[0],
            event,
            &CheckResult::NotSupported,
            &second_check(),
        )
        .unwrap();
    assert_eq!(sentences(&engine, "a1").await[0]["state"], "withdrawn");

    let expired = format!("---\nvalid_until: 2020-01-01\n---\n{changed}");
    write(&engine, &docs, "prices.md", &expired).await;
    let expired = sentences(&engine, "a1").await;
    assert_eq!(
        (&expired[1]["state"], &expired[1]["reason"]),
        (&json!("dirty"), &json!("document_not_valid"))
    );
}

#[tokio::test]
async fn a_place_of_a_removed_document_has_no_current_text() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path()).await;
    stored(&engine, &docs.id, "a1", "prices.md", &[SEATS]);
    rusqlite::Connection::open(dir.path().join("lumen.db"))
        .unwrap()
        .execute(
            "UPDATE documents SET removed_at = 5 WHERE uri = 'prices.md'",
            [],
        )
        .unwrap();
    let sentence = sentences(&engine, "a1").await.remove(0);
    assert_eq!(
        (&sentence["state"], &sentence["reason"]),
        (&json!("dirty"), &json!("document_removed"))
    );
    let place = &sentence["places"][0];
    assert_eq!(
        (&place["text"], &place["current"]),
        (&json!(SEATS), &Value::Null)
    );
}

#[tokio::test]
async fn the_lineage_says_whether_an_answer_belongs_to_a_chat() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path()).await;
    let store = &engine.store;
    stored(&engine, &docs.id, "asked", "prices.md", &[SEATS]);
    let chat = store
        .create_conversation(LOCAL_WORKSPACE, DEFAULT_PROJECT, "Prices", "owner")
        .unwrap();
    let new = NewMessage {
        parts: vec![Part::text("because")],
        ..NewMessage::default()
    };
    let message = store
        .add_message(LOCAL_WORKSPACE, &chat.id, &new, "owner")
        .unwrap();
    saved(
        &engine,
        &docs.id,
        "said",
        "prices.md",
        &[SEATS],
        Some(&message.id),
    );
    assert_eq!(lineage(&engine, None, "said").await.1["in_chat"], true);
    assert_eq!(lineage(&engine, None, "asked").await.1["in_chat"], false);
}

#[tokio::test]
async fn the_lineage_follows_the_access_rules_of_answers() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path()).await;
    let store = &engine.store;
    let hr = store.create_collection("hr", LlmPolicy::LocalOnly).unwrap();
    store.set_read_groups(&hr.id, &["hr".into()]).unwrap();
    write(&engine, &hr, "prices.md", DOCS[2].1).await;
    stored(&engine, &hr.id, "secret", "prices.md", &[SEATS]);
    let claims = stored(&engine, &docs.id, "open", "prices.md", &[SEATS]);
    let reader = key(&engine, "reader", &["hr"]);
    let outsider = key(&engine, "outsider", &["eng"]);

    assert_eq!(lineage(&engine, Some(&reader), "secret").await.0, 200);
    let refused = lineage(&engine, Some(&outsider), "secret").await;
    assert_eq!(refused.0, StatusCode::NOT_FOUND);
    assert_eq!(refused, lineage(&engine, Some(&outsider), "nothing").await);

    write(&engine, &docs, "prices.md", "# Empty\n").await;
    let hidden = store.documents(&hr.id).unwrap().remove(0);
    let event = store
        .verdict(LOCAL_WORKSPACE, &claims[0])
        .unwrap()
        .unwrap()
        .last_event;
    let elsewhere = Place {
        document_id: hidden.id,
        revision: 1,
        start: 0,
        end: 8,
        role: EvidenceRole::Support,
        score: 1.0,
    };
    let result = CheckResult::Supported(vec![elsewhere]);
    store
        .finish_check(LOCAL_WORKSPACE, &claims[0], event, &result, &second_check())
        .unwrap();
    for (key, places) in [(&reader, 1), (&outsider, 0)] {
        let (status, body) = lineage(&engine, Some(key), "open").await;
        assert_eq!(status, StatusCode::OK);
        let shown = body["sentences"][0]["places"].as_array().unwrap();
        assert_eq!(shown.len(), places, "{body}");
    }

    rusqlite::Connection::open(dir.path().join("lumen.db"))
        .unwrap()
        .execute_batch(&format!(
            "INSERT INTO workspaces (id, name, created_by, created_at, updated_at) VALUES ('other', 'other', 'x', 1, 1);
             UPDATE collections SET workspace_id = 'other' WHERE id = '{}';
             DELETE FROM claims WHERE trace_id = 'secret';",
            hr.id
        ))
        .unwrap();
    let admin = key(&engine, "admin", &["*"]);
    assert_eq!(
        lineage(&engine, Some(&admin), "secret").await.0,
        StatusCode::NOT_FOUND
    );
}

async fn changes(engine: &Arc<Engine>, key: Option<&str>, query: &str) -> Vec<Value> {
    let response = open(engine, key, &format!("/v1/answers/changed{query}")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn changed_answers_are_listed_only_for_those_who_may_read_them() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path()).await;
    let store = &engine.store;
    let hr = store.create_collection("hr", LlmPolicy::LocalOnly).unwrap();
    store.set_read_groups(&hr.id, &["hr".into()]).unwrap();
    write(&engine, &hr, "prices.md", DOCS[2].1).await;
    stored(&engine, &docs.id, "open", "prices.md", &[SEATS]);
    stored(&engine, &docs.id, "same", "prices.md", &[SUPPORT]);
    stored(&engine, &hr.id, "secret", "prices.md", &[SEATS]);
    assert!(changes(&engine, None, "").await.is_empty());

    let prices = DOCS[2].1.replace("two seats", "three seats");
    write(&engine, &docs, "prices.md", &prices).await;
    write(&engine, &hr, "prices.md", &prices).await;
    let listed = changes(&engine, None, "").await;
    let ids: Vec<&Value> = listed.iter().map(|a| &a["answer_id"]).collect();
    assert_eq!(ids, ["secret", "open"]);
    assert_eq!(listed[1]["question"], "why?");
    assert_eq!(listed[1]["collection_id"], docs.id);
    assert_eq!(listed[1]["answered_at"], 1);
    assert!(listed[1]["changed_at"].as_i64().unwrap() > 1);
    assert_eq!(listed[1]["sentences"], json!(["dirty"]));
    assert_eq!(changes(&engine, None, "?limit=1").await, listed[..1]);

    let outsider = key(&engine, "outsider", &["eng"]);
    assert_eq!(
        changes(&engine, Some(&outsider), "?limit=1").await,
        listed[1..]
    );
}

async fn check_answer(engine: &Arc<Engine>, key: Option<&str>, id: &str) -> Value {
    let mut request = Request::post("/mcp").header("content-type", "application/json");
    if let Some(key) = key {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "check_answer", "arguments": { "trace_id": id } } });
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request.body(Body::from(call.to_string())).unwrap())
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    serde_json::from_slice::<Value>(&bytes).unwrap()["result"].take()
}

async fn read(engine: &Arc<Engine>, uri: &str) -> Value {
    let response = open(engine, None, uri).await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn taken(rows: &mut [Value], field: &str) -> Vec<Value> {
    rows.iter_mut()
        .map(|row| row.as_object_mut().unwrap().remove(field).unwrap())
        .collect()
}

#[tokio::test]
async fn every_answer_format_adds_the_state_and_keeps_what_an_old_client_reads() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path()).await;
    stored(&engine, &docs.id, "a1", "prices.md", &[SEATS, SUPPORT]);
    let rows = |mut trace: Value| {
        let states = taken(trace["claim_rows"].as_array_mut().unwrap(), "state");
        (trace, states)
    };
    let nodes = |record: Value| {
        let mut nodes: Vec<Value> = record["@graph"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["@id"].as_str().unwrap().contains("/answer/claim/"))
            .cloned()
            .collect();
        let states = taken(&mut nodes, "lumen:state");
        (nodes, states)
    };
    let trace = "/v1/traces/a1";
    let provenance = "/v1/traces/a1/provenance";
    let (old_trace, states) = rows(read(&engine, trace).await);
    assert_eq!(states, ["live", "live", "unknown"]);
    let (old_nodes, states) = nodes(read(&engine, provenance).await);
    assert_eq!(states, ["live", "live", "unknown"]);

    let changed = DOCS[2].1.replace("two seats", "three seats");
    write(&engine, &docs, "prices.md", &changed).await;
    let (new_trace, states) = rows(read(&engine, trace).await);
    assert_eq!(states, ["dirty", "live", "unknown"]);
    assert_eq!(new_trace, old_trace);
    let (new_nodes, states) = nodes(read(&engine, provenance).await);
    assert_eq!(states, ["dirty", "live", "unknown"]);
    assert_eq!(new_nodes, old_nodes);
}

#[tokio::test]
async fn an_agent_can_ask_whether_an_old_answer_still_holds() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path()).await;
    stored(&engine, &docs.id, "a1", "prices.md", &[SEATS, SUPPORT]);
    let changed = DOCS[2].1.replace("two seats", "three seats");
    write(&engine, &docs, "prices.md", &changed).await;
    let result = check_answer(&engine, None, "a1").await;
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(
        result["structuredContent"],
        lineage(&engine, None, "a1").await.1
    );
    let text = result["content"][0]["text"].as_str().unwrap();
    assert!(
        text.starts_with("Sentences that still hold: 1 of 3."),
        "{text}"
    );
    assert!(text.contains(&format!("[dirty] {SEATS} [S1]")), "{text}");
    assert!(text.contains("prices.md now says: "), "{text}");
    assert!(text.contains("three seats"), "{text}");
    assert!(text.contains(&format!("[live] {SUPPORT} [S1]")), "{text}");
    assert!(text.contains("[unknown] Nobody knows this."), "{text}");

    engine
        .store
        .set_read_groups(&docs.id, &["hr".into()])
        .unwrap();
    let outsider = key(&engine, "outsider", &["eng"]);
    let refused = check_answer(&engine, Some(&outsider), "a1").await;
    assert_eq!(refused["isError"], true);
    assert_eq!(refused, check_answer(&engine, Some(&outsider), "no").await);
}

async fn next_event(stream: &mut axum::body::BodyDataStream) -> Value {
    let next = async {
        loop {
            let bytes = stream.next().await.unwrap().unwrap();
            let frame = String::from_utf8(bytes.to_vec()).unwrap();
            if let Some(data) = frame.lines().find_map(|l| l.strip_prefix("data:")) {
                let data: Value = serde_json::from_str(data.trim()).unwrap();
                assert!(frame.starts_with(&format!("event: {}\n", data["type"].as_str().unwrap())));
                return data;
            }
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(20), next)
        .await
        .expect("no event arrived")
}

#[tokio::test]
async fn listeners_hear_when_sentences_of_an_answer_they_may_read_change() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path()).await;
    let hr = engine
        .store
        .create_collection("hr", LlmPolicy::LocalOnly)
        .unwrap();
    engine
        .store
        .set_read_groups(&hr.id, &["hr".into()])
        .unwrap();
    write(&engine, &hr, "prices.md", DOCS[2].1).await;
    stored(&engine, &hr.id, "secret", "prices.md", &[SEATS]);
    stored(&engine, &docs.id, "a1", "prices.md", &[SEATS, SUPPORT]);
    let outsider = key(&engine, "outsider", &["eng"]);
    let mut stream = open(&engine, Some(&outsider), "/v1/events")
        .await
        .into_body()
        .into_data_stream();
    assert_eq!(next_event(&mut stream).await, json!({ "type": "resync" }));
    let watching = lumen_server::api::evidence::watch(engine.clone());
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    let changed = DOCS[2].1.replace("two seats", "three seats");
    let edit = |collection: &Collection| {
        let doc = SourceDoc {
            uri: "prices.md".into(),
            title: "prices.md".into(),
            kind: DocKind::Markdown,
            language: None,
            text: changed.clone(),
        };
        engine.store.upsert_document(&collection.id, &doc).unwrap();
    };
    edit(&hr);
    edit(&docs);
    assert_eq!(
        next_event(&mut stream).await,
        json!({ "type": "answer", "answer_id": "a1", "collection_id": docs.id,
            "sentences": [{ "sentence_index": 0, "state": "dirty" }] })
    );

    for i in 0..101 {
        stored(&engine, &docs.id, &format!("b{i}"), "prices.md", &[SUPPORT]);
    }
    let empty = SourceDoc {
        uri: "prices.md".into(),
        title: "prices.md".into(),
        kind: DocKind::Markdown,
        language: None,
        text: "# Empty\n".into(),
    };
    engine.store.upsert_document(&docs.id, &empty).unwrap();
    assert_eq!(next_event(&mut stream).await, json!({ "type": "resync" }));
    watching.abort();
}

fn answered(engine: &Engine, collection: &str, trace: &str, quotes: &[&str]) -> String {
    let store = &engine.store;
    stored(engine, collection, trace, "prices.md", quotes);
    let chat = store
        .create_conversation(LOCAL_WORKSPACE, DEFAULT_PROJECT, "Prices", "owner")
        .unwrap();
    let new = NewMessage {
        parts: vec![Part::text("because")],
        ..NewMessage::default()
    };
    let message = store
        .add_message(LOCAL_WORKSPACE, &chat.id, &new, "owner")
        .unwrap();
    store
        .link_trace(LOCAL_WORKSPACE, &message.id, trace)
        .unwrap();
    message.id
}

fn report(engine: &Engine, content: &str, message: Option<String>) -> Output {
    let new = NewOutput {
        project_id: DEFAULT_PROJECT.into(),
        kind: OutputKind::Document,
        title: "Plans".into(),
        first: NewVersion {
            content: content.into(),
            made_by: MadeBy::Model,
            message_id: message,
            ..NewVersion::default()
        },
        ..NewOutput::default()
    };
    engine
        .store
        .create_output(LOCAL_WORKSPACE, &new, "owner")
        .unwrap()
}

fn edited(engine: &Engine, output: &Output, content: &str) {
    let new = NewVersion {
        content: content.into(),
        made_by: MadeBy::User,
        ..NewVersion::default()
    };
    engine
        .store
        .add_output_version(LOCAL_WORKSPACE, &output.id, &new, "owner")
        .unwrap();
}

async fn states(engine: &Arc<Engine>, output: &Output) -> Vec<(String, String)> {
    let uri = format!("/v1/outputs/{}/lineage", output.id);
    let response = open(engine, None, &uri).await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    body["sentences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let text = s["text"].as_str().unwrap().to_owned();
            (text, s["state"].as_str().unwrap().to_owned())
        })
        .collect()
}

fn said(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows.iter()
        .map(|(text, state)| (text.to_string(), state.to_string()))
        .collect()
}

#[tokio::test]
async fn a_report_keeps_its_links_through_editing_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path()).await;
    let message = answered(&engine, &docs.id, "said", &[SEATS, SUPPORT]);
    let written = format!("{SEATS} {SUPPORT} Nobody else said this.");
    let output = report(&engine, &written, Some(message));
    assert_eq!(
        states(&engine, &output).await,
        said(&[
            (SEATS, "live"),
            (SUPPORT, "live"),
            ("Nobody else said this.", "not_checked")
        ])
    );

    edited(&engine, &output, &format!("{SUPPORT} {SEATS}"));
    assert_eq!(
        states(&engine, &output).await,
        said(&[(SUPPORT, "live"), (SEATS, "live")])
    );

    let changed = "The basic plan includes five seats.";
    edited(&engine, &output, &format!("- {SUPPORT}\n- {changed}"));
    assert_eq!(
        states(&engine, &output).await,
        said(&[
            (&format!("- {SUPPORT}"), "live"),
            (&format!("- {changed}"), "edited")
        ])
    );

    let copy = report(&engine, "Start.", None);
    edited(&engine, &copy, SEATS);
    assert_eq!(states(&engine, &copy).await, said(&[(SEATS, "live")]));

    let doc = SourceDoc {
        uri: "prices.md".into(),
        title: "prices.md".into(),
        kind: DocKind::Markdown,
        language: None,
        text: DOCS[2].1.replace("two seats", "three seats"),
    };
    engine.store.upsert_document(&docs.id, &doc).unwrap();
    assert_eq!(states(&engine, &copy).await, said(&[(SEATS, "dirty")]));

    let outsider = key(&engine, "outsider", &["eng"]);
    let uri = format!("/v1/outputs/{}/lineage", output.id);
    let refused = open(&engine, Some(&outsider), &uri).await;
    assert_eq!(refused.status(), StatusCode::NOT_FOUND);
}
