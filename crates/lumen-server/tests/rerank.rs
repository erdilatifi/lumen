use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_core::events::StageTimings;
use lumen_core::pack::Source;
use lumen_core::types::{Chunk, DocKind, Hit, LlmPolicy, SourceDoc};
use lumen_server::rerank::Observe;
use lumen_server::retrieve::RetrieveRequest;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    ClaimDraft, ClaimEvidence, ClaimRecord, Exposure, LearnSettings, NewArtefact, RERANKER,
    Sampling, TraceRecord, scope_of,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const FEATURES: [&str; 7] = [
    "dense", "bm25", "rank", "cross", "support", "age", "affinity",
];
const EVIDENCE: &str = "The cache stores entries on the local disk.";

fn engine_at(dir: &std::path::Path, explore: bool) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    let consolidation = lumen_server::config::ConsolidationConfig {
        explore,
        ..Default::default()
    };
    Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: Vec::new(),
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 6000,
        latency_budget_ms: 20_000,
        no_llm: true,
        verify_open: false,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling: Default::default(),
        capture_verify: true,
        retention_days: 90,
        review: Default::default(),
        consolidation,
    })
    .unwrap()
}

async fn indexed(engine: &Arc<Engine>) -> String {
    let collection = engine
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
    let docs: Vec<SourceDoc> = [
        (
            "a.md",
            "Ownership rules govern how a Rust program manages memory. Each value has one owner.",
        ),
        (
            "b.md",
            "A reference borrows a value without taking ownership of it. References must be valid.",
        ),
        (
            "c.md",
            "Lifetimes describe how long a reference to a value stays valid in the program.",
        ),
        (
            "d.md",
            "Moving a heap value leaves the original variable invalid; the owner changes.",
        ),
    ]
    .iter()
    .map(|(uri, text)| SourceDoc {
        uri: (*uri).into(),
        title: (*uri).into(),
        kind: DocKind::Markdown,
        language: None,
        text: (*text).into(),
    })
    .collect();
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(&collection, docs.into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    collection.id
}

fn promote(engine: &Engine, collection: &str, weights: [f64; 7]) {
    let scope = scope_of(Some(collection));
    engine
        .store
        .promote_artefact(
            &NewArtefact {
                kind: RERANKER,
                scope: &scope,
                base_model: "fused",
                train_labels_hash: &format!("{weights:?}"),
                payload: json!({ "features": FEATURES, "weights": weights }),
                gate_report: None,
            },
            1,
        )
        .unwrap();
}

fn request() -> RetrieveRequest {
    RetrieveRequest {
        collection: "docs".into(),
        query: "Who owns a value in a Rust program?".into(),
        ..RetrieveRequest::default()
    }
}

fn order(hits: &[Hit]) -> Vec<String> {
    hits.iter().map(|h| h.document_uri.clone()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn zero_weights_and_logging_leave_the_ranking_as_it_was_and_learned_weights_change_it() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_at(dir.path(), false);
    let collection = indexed(&engine).await;
    let plain = engine.retrieve(&request()).await.unwrap();
    assert!(plain.exposures.is_empty());

    let observe = Observe {
        seed: "trace".into(),
        explore: false,
    };
    let logged = engine
        .retrieve_observed(&request(), Some(&observe))
        .await
        .unwrap();
    assert_eq!(order(&logged.hits), order(&plain.hits));
    assert_eq!(
        serde_json::to_value(&logged.sources).unwrap(),
        serde_json::to_value(&plain.sources).unwrap()
    );
    assert_eq!(logged.exposures.len(), logged.hits.len());
    assert!(
        logged
            .exposures
            .iter()
            .all(|e| !e.explored && e.pair.is_none())
    );

    promote(&engine, &collection, [0.0; 7]);
    let zero = engine.retrieve(&request()).await.unwrap();
    assert_eq!(order(&zero.hits), order(&plain.hits));
    assert_eq!(
        serde_json::to_value(&zero.sources).unwrap(),
        serde_json::to_value(&plain.sources).unwrap()
    );

    let mut against_rank = [0.0; 7];
    against_rank[2] = -100.0;
    promote(&engine, &collection, against_rank);
    let learned = engine.retrieve(&request()).await.unwrap();
    let mut reversed = order(&plain.hits);
    reversed.reverse();
    assert_eq!(order(&learned.hits), reversed);
    assert!(learned.hits.iter().enumerate().all(|(i, h)| h.rank == i));
}

#[tokio::test(flavor = "multi_thread")]
async fn exploration_swaps_adjacent_sources_and_records_the_assignment() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_at(dir.path(), true);
    indexed(&engine).await;
    let plain = engine.retrieve(&request()).await.unwrap();
    assert!(plain.sources.len() >= 2);
    let mut swapped = false;
    for seed in 0..400 {
        let observe = Observe {
            seed: seed.to_string(),
            explore: true,
        };
        let r = engine
            .retrieve_observed(&request(), Some(&observe))
            .await
            .unwrap();
        for (i, source) in r.sources.iter().enumerate() {
            assert_eq!(source.tag, format!("S{}", i + 1));
        }
        assert!(r.exposures.iter().all(|e| e.explored));
        if r.exposures.iter().any(|e| e.swapped) {
            swapped = true;
            let moved: Vec<_> = r.sources.iter().map(|s| s.chunk_ids.clone()).collect();
            let before: Vec<_> = plain.sources.iter().map(|s| s.chunk_ids.clone()).collect();
            assert_ne!(moved, before);
            break;
        }
    }
    assert!(swapped);
}

async fn call(engine: &Arc<Engine>, uri: &str, body: Value) -> (StatusCode, Vec<u8>) {
    let app = lumen_server::api::router(engine.clone());
    let request = Request::post(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, bytes.to_vec())
}

async fn ask(engine: &Arc<Engine>) -> String {
    let (status, bytes) = call(
        engine,
        "/v1/query",
        json!({ "collection": "docs", "query": "Who owns a value in a Rust program?", "stream": true }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let text = String::from_utf8(bytes).unwrap();
    let id = text
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find_map(|v| v["trace_id"].as_str().map(String::from))
        .unwrap();
    for _ in 0..200 {
        if !engine.store.exposures(&id).unwrap().is_empty() {
            return id;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("no retrieval features were written for {id}");
}

async fn open_first_source(engine: &Arc<Engine>, trace: &str) -> Value {
    let (status, bytes) = call(
        engine,
        "/v1/feedback/signals",
        json!({ "trace_id": trace, "kind": "open_source", "source": "S1" }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn with_exploration_off_implicit_signals_are_stored_but_never_used() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_at(dir.path(), false);
    indexed(&engine).await;
    let trace = ask(&engine).await;
    let before = engine.store.rerank_queries().unwrap();
    assert_eq!(open_first_source(&engine, &trace).await["explored"], false);
    assert_eq!(engine.store.signals_for_trace(&trace).unwrap().len(), 1);
    let after = engine.store.rerank_queries().unwrap();
    assert_eq!(before, after);
    assert!(after.iter().all(|q| q.query.clicks.is_empty()));
    assert!(
        engine
            .store
            .rerank_candidates(lumen_core::now_ms())
            .unwrap()
            .is_empty()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn with_exploration_on_an_opened_source_becomes_a_click_at_its_position() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_at(dir.path(), true);
    indexed(&engine).await;
    let trace = ask(&engine).await;
    assert_eq!(open_first_source(&engine, &trace).await["explored"], true);
    let signal = &engine.store.signals_for_trace(&trace).unwrap()[0];
    assert_eq!(signal.position, Some(0));
    let queries = engine.store.rerank_queries().unwrap();
    assert_eq!(queries[0].query.clicks.len(), 1);
    let (status, _) = call(
        &engine,
        "/v1/feedback/signals",
        json!({ "trace_id": trace, "kind": "copy_span", "source": "S1" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(engine.store.signals_for_trace(&trace).unwrap().len(), 2);
    let queries = engine.store.rerank_queries().unwrap();
    assert_eq!(queries[0].query.clicks.len(), 1);
    let (status, _) = call(
        &engine,
        "/v1/feedback/signals",
        json!({ "trace_id": trace, "kind": "scroll", "source": "S1" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

fn chunk(n: usize, rank: usize, text: &str) -> Hit {
    Hit {
        pk: (n * 10 + rank) as u64,
        chunk: Chunk {
            id: format!("c{n}-{rank}"),
            index_id: "i".into(),
            document_id: format!("d{n}-{rank}"),
            revision: 1,
            ordinal: 0,
            start: 0,
            end: text.chars().count(),
            heading_path: Vec::new(),
            text: text.into(),
            tokens: 12,
        },
        document_uri: format!("{n}-{rank}.md"),
        document_title: "doc".into(),
        dense_rank: Some(rank),
        dense_score: Some(0.5),
        keyword_rank: None,
        keyword_score: None,
        fused_rank: rank,
        fused_score: 0.1 - rank as f32 * 0.001,
        rerank_score: None,
        rank,
        in_context: rank != 1,
    }
}

fn labelled_trace(engine: &Engine, db: &rusqlite::Connection, n: usize, claim: &str) -> String {
    let texts = [
        "Bread dough rises faster in a warm kitchen.",
        "Tides follow the pull of the moon on the oceans.",
        EVIDENCE,
    ];
    let hits: Vec<Hit> = texts
        .iter()
        .enumerate()
        .map(|(r, t)| chunk(n, r, t))
        .collect();
    let trace = TraceRecord {
        id: format!("t{n}"),
        collection_id: Some("kb".into()),
        index_id: None,
        kind: "answer".into(),
        origin: "test".into(),
        query: "where are cache entries stored".into(),
        answer: Some(claim.into()),
        abstained: false,
        confidence: None,
        coverage: None,
        top_score: None,
        generator: None,
        timings: StageTimings::default(),
        sources: hits
            .iter()
            .filter(|h| h.in_context)
            .enumerate()
            .map(|(i, h)| Source {
                tag: format!("S{}", i + 1),
                document_id: h.chunk.document_id.clone(),
                revision: 1,
                chunk_ids: vec![h.chunk.id.clone()],
                start: 0,
                end: h.chunk.end,
                text: h.chunk.text.clone(),
                tokens: 12,
                score: 0.0,
            })
            .collect(),
        hits: hits.clone(),
        claims: Vec::new(),
        repairs: Vec::new(),
        abstain: None,
        status: None,
        shown_answer: None,
        completeness_note: None,
        created_at: n as i64,
    };
    let record = ClaimRecord::new(
        ClaimDraft {
            trace_id: trace.id.clone(),
            collection_id: trace.collection_id.clone(),
            sentence_index: 0,
            claim_text: claim.into(),
            evidence: vec![ClaimEvidence::new(
                format!("d{n}-2"),
                None,
                0,
                EVIDENCE.chars().count(),
                EVIDENCE,
            )],
            verdict: "supported".into(),
            score: 0.9,
            scores: json!({}),
            model_id: "m".into(),
            backend: "lexical".into(),
            probability: 0.9,
            disagreement: false,
            created_at: n as i64,
        },
        &Sampling::default(),
    );
    engine
        .store
        .insert_trace_with_claims(&trace, std::slice::from_ref(&record))
        .unwrap();
    let exposures: Vec<Exposure> = hits
        .iter()
        .enumerate()
        .map(|(rank, h)| {
            let mut x = [0.0; 7];
            x[4] = if rank == 2 { 0.4 } else { -0.3 };
            Exposure {
                chunk_id: h.chunk.id.clone(),
                document_id: h.chunk.document_id.clone(),
                start: 0,
                end: h.chunk.end,
                source_tag: (rank != 1).then(|| format!("S{}", rank / 2 + 1)),
                position: (rank != 1).then_some(rank / 2),
                base: 1.0 - rank as f64 * 0.01,
                x,
                explored: false,
                pair: None,
                swapped: false,
                tier: 1,
            }
        })
        .collect();
    engine
        .store
        .insert_exposures(&trace.id, &exposures)
        .unwrap();
    db.execute(
        "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic, votes,
         blind_votes, champion_supported, run_id, updated_at)
         VALUES (?1, 'trusted', 1, 0.99, 0.98, 2, 2, 1, 'r', 1)",
        [&record.id],
    )
    .unwrap();
    record.id
}

fn seeded(dir: &std::path::Path, held_claim: &str) -> Arc<Engine> {
    let engine = engine_at(dir, false);
    let db = rusqlite::Connection::open(engine.config.db_path()).unwrap();
    let mut held = Vec::new();
    for n in 0..140 {
        if n < 60 {
            labelled_trace(&engine, &db, n, EVIDENCE);
        } else {
            held.push(labelled_trace(&engine, &db, n, held_claim));
        }
    }
    db.execute(
        "INSERT INTO holdouts (id, scope, claim_ids, query_budget) VALUES ('h', 'collection:kb', ?1, 20)",
        [serde_json::to_string(&held).unwrap()],
    )
    .unwrap();
    engine
}

fn judge(engine: &Engine, trace: &str) {
    let db = rusqlite::Connection::open(engine.config.db_path()).unwrap();
    db.execute(
        "INSERT INTO labellers (id, principal, created_at) VALUES ('r', 'r', 1)",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, shown, created_at)
         SELECT 'j', id, 'r', 'supported', 'human', 'blind', 'audit', '{}', 5 FROM claims WHERE trace_id = ?1",
        [trace],
    )
    .unwrap();
}

fn open_gate() -> LearnSettings {
    LearnSettings {
        noise: 0.0,
        ..LearnSettings::default()
    }
}

fn age_the_shadow(engine: &Engine) {
    rusqlite::Connection::open(engine.config.db_path())
        .unwrap()
        .execute(
            "UPDATE artefacts SET status_at = 0 WHERE kind = 'reranker' AND status = 'shadow'",
            [],
        )
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_shipped_noise_charge_refuses_promotion_and_spends_no_holdout_query() {
    let dir = tempfile::tempdir().unwrap();
    let engine = seeded(dir.path(), EVIDENCE);
    let reports = lumen_server::rerank::update(&engine, &LearnSettings::default())
        .await
        .unwrap();
    let report = &reports[0]["report"];
    assert_eq!(report["gates"][0]["name"], "replay_not_run");
    assert_eq!(report["gates"][1]["name"], "G3_noise_charge");
    assert_eq!(report["passed"], false);
    assert_eq!(engine.store.champion_weights("kb").unwrap(), None);
    assert!(engine.store.reranker_shadows().unwrap().is_empty());
    assert_eq!(engine.store.holdouts().unwrap()[0].queries_used, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_candidate_passing_replay_and_g3_shadows_first_and_serves_only_after_the_live_check() {
    let dir = tempfile::tempdir().unwrap();
    let engine = seeded(dir.path(), EVIDENCE);
    let reports = lumen_server::rerank::update(&engine, &open_gate())
        .await
        .unwrap();
    let gates = &reports[0]["report"]["gates"];
    assert_eq!(gates[0]["name"], "replay_order", "{reports:?}");
    assert_eq!(gates[0]["passed"], true, "{reports:?}");
    assert_eq!(gates[1]["name"], "G3_local_risk", "{reports:?}");
    assert_eq!(gates[1]["released"], 80, "{reports:?}");
    assert_eq!(reports[0]["report"]["passed"], true);
    assert_eq!(engine.store.holdouts().unwrap()[0].queries_used, 1);
    assert_eq!(engine.store.champion_weights("kb").unwrap(), None);
    let shadows = engine.store.reranker_shadows().unwrap();
    assert_eq!(shadows.len(), 1);
    assert!(!shadows[0].ready(lumen_core::now_ms()));

    let again = lumen_server::rerank::update(&engine, &open_gate())
        .await
        .unwrap();
    assert!(again.is_empty(), "{again:?}");
    assert_eq!(engine.store.champion_weights("kb").unwrap(), None);
    assert_eq!(engine.store.holdouts().unwrap()[0].queries_used, 1);

    age_the_shadow(&engine);
    let finished = lumen_server::rerank::update(&engine, &open_gate())
        .await
        .unwrap();
    assert_eq!(finished[0]["report"]["gates"][0]["name"], "G5_shadow");
    assert_eq!(finished[0]["report"]["passed"], true, "{finished:?}");
    assert!(engine.store.champion_weights("kb").unwrap().is_some());
    assert!(engine.store.reranker_shadows().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_label_given_after_the_update_began_does_not_train_the_reranker() {
    let later = lumen_core::now_ms() + 3_600_000;
    for (judged_at, staged) in [(1, 1), (later, 0)] {
        let dir = tempfile::tempdir().unwrap();
        let engine = seeded(dir.path(), EVIDENCE);
        let db = rusqlite::Connection::open(engine.config.db_path()).unwrap();
        db.execute(
            "INSERT INTO labellers (id, principal, created_at) VALUES ('r', 'r', 1)",
            [],
        )
        .unwrap();
        for n in 0..60 {
            let claims = engine.store.claims_for_trace(&format!("t{n}")).unwrap();
            db.execute(
                "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, shown, created_at)
                 VALUES (?1, ?2, 'r', 'supported', 'human', 'blind', 'audit', '{}', ?3)",
                rusqlite::params![format!("j{n}"), claims[0].id, judged_at],
            )
            .unwrap();
        }
        lumen_server::rerank::update(&engine, &open_gate())
            .await
            .unwrap();
        assert_eq!(engine.store.reranker_shadows().unwrap().len(), staged);
        engine.store.forget_trace("t5", later + 1).unwrap().unwrap();
        assert!(engine.store.reranker_shadows().unwrap().is_empty());
    }
}

#[test]
fn a_trace_deleted_while_the_reranker_trains_leaves_no_reranker_behind() {
    let dir = tempfile::tempdir().unwrap();
    let engine = seeded(dir.path(), EVIDENCE);
    let now = lumen_core::now_ms();
    let candidate = engine.store.rerank_candidates(now).unwrap().remove(0);
    engine.store.forget_trace("t5", now).unwrap().unwrap();
    let staged = engine.store.stage_reranker(&candidate, json!({}), now);
    assert_eq!(staged.unwrap(), None);
    let fresh = engine.store.rerank_candidates(now).unwrap().remove(0);
    let staged = engine.store.stage_reranker(&fresh, json!({}), now);
    assert!(staged.unwrap().is_some());
}

#[test]
fn a_reranker_withdrawn_during_its_live_check_is_not_promoted() {
    let dir = tempfile::tempdir().unwrap();
    let engine = seeded(dir.path(), EVIDENCE);
    let db = rusqlite::Connection::open(engine.config.db_path()).unwrap();
    db.execute(
        "INSERT INTO feedback (id, trace_id, verdict, created_at) VALUES ('f', 't5', 'wrong_source', 5)",
        [],
    )
    .unwrap();
    judge(&engine, "t5");
    let now = lumen_core::now_ms();
    let candidate = engine.store.rerank_candidates(now).unwrap().remove(0);
    let id = engine
        .store
        .stage_reranker(&candidate, json!({}), now)
        .unwrap()
        .unwrap();
    let shadow = engine.store.reranker_shadows().unwrap().remove(0);
    let done = engine.store.forget_trace("t5", now + 1).unwrap().unwrap();
    assert_eq!(done.flagged, std::slice::from_ref(&id));
    let finished = engine.store.finish_reranker_shadow(&shadow, true, now + 2);
    assert!(!finished.unwrap());
    assert_eq!(engine.store.champion_weights("kb").unwrap(), None);
    let all = engine.store.stored_artefacts().unwrap();
    assert_eq!(all.iter().find(|a| a.id == id).unwrap().status, "rejected");
}

#[test]
fn feedback_given_after_the_update_began_waits_for_the_next_update() {
    let dir = tempfile::tempdir().unwrap();
    let engine = seeded(dir.path(), EVIDENCE);
    let now = lumen_core::now_ms();
    let used = |at: i64| {
        let c = engine.store.rerank_candidates(at).unwrap().remove(0);
        c.train.len() + c.held.len()
    };
    let before = used(now);
    rusqlite::Connection::open(engine.config.db_path())
        .unwrap()
        .execute(
            "INSERT INTO feedback (id, trace_id, verdict, created_at) VALUES ('f', 't5', 'wrong_source', ?1)",
            [now + 10],
        )
        .unwrap();
    assert_eq!((used(now), used(now + 10)), (before - 1, before));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shadowed_candidate_without_live_labels_keeps_shadowing() {
    let dir = tempfile::tempdir().unwrap();
    let engine = seeded(dir.path(), EVIDENCE);
    lumen_server::rerank::update(&engine, &open_gate())
        .await
        .unwrap();
    let db = rusqlite::Connection::open(engine.config.db_path()).unwrap();
    db.execute(
        "UPDATE artefacts SET status_at = 9000000000000 - 1296000000 WHERE kind = 'reranker' AND status = 'shadow'",
        [],
    )
    .unwrap();
    let waiting = lumen_server::rerank::update(&engine, &open_gate())
        .await
        .unwrap();
    assert!(waiting.is_empty(), "{waiting:?}");
    assert_eq!(engine.store.champion_weights("kb").unwrap(), None);
    assert_eq!(engine.store.reranker_shadows().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn g3_decides_like_ask_and_withholds_what_the_evidence_does_not_hold() {
    let other = tempfile::tempdir().unwrap();
    let engine = seeded(
        other.path(),
        "Penguins migrate across the Sahara every winter.",
    );
    let reports = lumen_server::rerank::update(&engine, &open_gate())
        .await
        .unwrap();
    let report = &reports[0]["report"];
    let g3 = &report["gates"][1];
    assert_eq!(g3["released"], 0, "{reports:?}");
    assert_eq!(g3["passed"], false);
    assert_eq!(report["passed"], false);
    assert_eq!(engine.store.champion_weights("kb").unwrap(), None);
    assert!(engine.store.reranker_shadows().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_alarm_in_the_scope_rolls_the_promoted_reranker_back() {
    let dir = tempfile::tempdir().unwrap();
    let engine = seeded(dir.path(), EVIDENCE);
    let collection = "kb";
    promote(&engine, collection, [0.0, 0.0, -100.0, 0.0, 0.0, 0.0, 0.0]);
    assert!(engine.store.champion_weights(collection).unwrap().is_some());
    engine
        .store
        .roll_back_kind(
            &scope_of(Some(collection)),
            RERANKER,
            "reranker_rolled_back",
            json!("test"),
            5,
        )
        .unwrap();
    assert_eq!(engine.store.champion_weights(collection).unwrap(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_shown_chunks_carry_cited_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_at(dir.path(), false);
    let db = rusqlite::Connection::open(engine.config.db_path()).unwrap();
    labelled_trace(&engine, &db, 0, EVIDENCE);
    engine
        .store
        .insert_exposures(
            "t0",
            &[Exposure {
                chunk_id: "overlap".into(),
                document_id: "d0-2".into(),
                start: 5,
                end: 60,
                source_tag: None,
                position: None,
                base: 0.5,
                x: [0.0; 7],
                explored: false,
                pair: None,
                swapped: false,
                tier: 1,
            }],
        )
        .unwrap();
    let queries = engine.store.rerank_queries().unwrap();
    let relevant: Vec<usize> = queries[0]
        .query
        .judged
        .iter()
        .filter(|j| j.relevant)
        .map(|j| j.candidate)
        .collect();
    assert_eq!(queries[0].query.candidates.len(), 4);
    assert_eq!(relevant, vec![2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn held_out_labels_do_not_feed_the_support_prior() {
    let dir = tempfile::tempdir().unwrap();
    let engine = seeded(dir.path(), EVIDENCE);
    engine.store.refresh_chunk_support().unwrap();
    let support = engine
        .store
        .chunk_support(&["c0-2".into(), "c70-2".into()])
        .unwrap();
    assert_eq!(support.get("c0-2"), Some(&(1, 1)));
    assert!(!support.contains_key("c70-2"));
}

#[test]
fn deleting_a_trace_clears_the_support_counts_of_the_passages_it_showed() {
    let dir = tempfile::tempdir().unwrap();
    let engine = seeded(dir.path(), EVIDENCE);
    judge(&engine, "t5");
    engine.store.refresh_chunk_support().unwrap();
    let ids = ["c5-2".to_string(), "c6-2".to_string()];
    let before = engine.store.chunk_support(&ids).unwrap();
    assert_eq!((before.len(), before.get("c5-2")), (2, Some(&(1, 1))));
    engine.store.forget_trace("t5", 5).unwrap().unwrap();
    let after = engine.store.chunk_support(&ids).unwrap();
    assert_eq!((after.len(), after.get("c6-2")), (1, Some(&(1, 1))));
}

#[test]
fn support_counts_read_before_a_deletion_are_not_written_back() {
    let dir = tempfile::tempdir().unwrap();
    let engine = seeded(dir.path(), EVIDENCE);
    judge(&engine, "t5");
    let store = &engine.store;
    let read = store.count_chunk_support().unwrap();
    store.forget_trace("t5", 5).unwrap().unwrap();
    assert!(!store.keep_chunk_support(&read).unwrap());
    let ids = ["c5-2".to_string(), "c6-2".to_string()];
    assert!(store.chunk_support(&ids).unwrap().is_empty());
    store.refresh_chunk_support().unwrap();
    let after = store.chunk_support(&ids).unwrap();
    assert_eq!((after.len(), after.get("c6-2")), (1, Some(&(1, 1))));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reranker_withdrawn_by_a_held_out_deletion_is_staged_again() {
    let dir = tempfile::tempdir().unwrap();
    let engine = seeded(dir.path(), EVIDENCE);
    judge(&engine, "t100");
    let first = lumen_server::rerank::update(&engine, &open_gate())
        .await
        .unwrap();
    assert_eq!(first[0]["report"]["staged"], true);
    let id = engine
        .store
        .reranker_shadows()
        .unwrap()
        .remove(0)
        .artefact
        .id;
    let now = lumen_core::now_ms();
    let done = engine.store.forget_trace("t100", now).unwrap().unwrap();
    assert_eq!(done.flagged, std::slice::from_ref(&id));
    assert!(engine.store.reranker_shadows().unwrap().is_empty());
    let again = lumen_server::rerank::update(&engine, &open_gate())
        .await
        .unwrap();
    assert_eq!(again[0]["report"]["staged"], true);
    let shadow = engine.store.reranker_shadows().unwrap().remove(0);
    assert_eq!(shadow.artefact.id, id);
    let kept = engine.store.finish_reranker_shadow(&shadow, false, now + 5);
    assert!(kept.unwrap());
    let refused = lumen_server::rerank::update(&engine, &open_gate())
        .await
        .unwrap();
    assert_eq!(refused[0]["report"]["passed"], true);
    assert_eq!(refused[0]["report"]["staged"], false);
    assert!(engine.store.reranker_shadows().unwrap().is_empty());
}
