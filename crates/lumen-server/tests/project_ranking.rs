use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_core::events::StageTimings;
use lumen_core::pack::Source;
use lumen_core::types::{Chunk, DocKind, Hit, LlmPolicy, SourceDoc};
use lumen_server::config::ConsolidationConfig;
use lumen_server::retrieve::RetrieveRequest;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    ClaimDraft, ClaimEvidence, ClaimRecord, Exposure, LOCAL_WORKSPACE, LearnSettings, MessageRole,
    MessageStatus, NewArtefact, NewMessage, NewProject, NewPromotion, Part, ProjectVerdict,
    PromotionAction, RERANKER, Role, Sampling, TraceRecord, project_scope, scope_of,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const FEATURES: [&str; 7] = [
    "dense", "bm25", "rank", "cross", "support", "age", "affinity",
];
const EVIDENCE: &str = "The cache stores entries on the local disk.";
const OTHER: &str = "Bread dough rises faster in a warm kitchen.";
const TEXTS: [&str; 3] = [
    OTHER,
    "Tides follow the pull of the moon on the oceans.",
    EVIDENCE,
];

fn engine_at(dir: &std::path::Path, ranking: bool) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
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
        consolidation: ConsolidationConfig {
            project_ranking: ranking,
            ..Default::default()
        },
    })
    .unwrap()
}

struct Desk {
    engine: Arc<Engine>,
    project: String,
    conversation: String,
    _dir: Option<tempfile::TempDir>,
}

#[derive(Clone, Copy)]
struct Answered {
    n: usize,
    chunks: usize,
    cited: usize,
    at: i64,
}

fn answered(n: usize) -> Answered {
    Answered {
        n,
        chunks: n,
        cited: 2,
        at: n as i64,
    }
}

fn hit(n: usize, rank: usize) -> Hit {
    let text = TEXTS[rank];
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

fn against_rank(strength: f64) -> Value {
    let mut weights = [0.0; 7];
    weights[2] = -strength;
    json!({ "features": FEATURES, "weights": weights })
}

impl Desk {
    fn sql(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.engine.config.db_path()).unwrap()
    }

    fn count(&self, table: &str) -> i64 {
        self.sql()
            .query_row(
                &format!("SELECT count(*) FROM {table} WHERE scope = ?1"),
                [self.scope()],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn scope(&self) -> String {
        project_scope(&self.project)
    }

    fn trace(&self, a: Answered) -> String {
        let store = &self.engine.store;
        let claimed = TEXTS[a.cited];
        let message = store
            .add_message(
                LOCAL_WORKSPACE,
                &self.conversation,
                &NewMessage {
                    parent_id: None,
                    role: MessageRole::Assistant,
                    parts: vec![Part::text(claimed)],
                    answer_kind: None,
                    connection_id: None,
                    model: None,
                    status: MessageStatus::Done,
                    imported: false,
                },
                "erin",
            )
            .unwrap()
            .id;
        let hits: Vec<Hit> = (0..3).map(|rank| hit(a.chunks, rank)).collect();
        let trace = TraceRecord {
            id: format!("t{}", a.n),
            collection_id: Some("kb".into()),
            index_id: None,
            kind: "answer".into(),
            origin: "test".into(),
            query: "where are cache entries stored".into(),
            answer: Some(claimed.into()),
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
            created_at: a.at,
        };
        let record = ClaimRecord::new(
            ClaimDraft {
                trace_id: trace.id.clone(),
                collection_id: trace.collection_id.clone(),
                sentence_index: 0,
                claim_text: claimed.into(),
                evidence: vec![ClaimEvidence::new(
                    format!("d{}-{}", a.chunks, a.cited),
                    None,
                    0,
                    claimed.chars().count(),
                    claimed,
                )],
                verdict: "supported".into(),
                score: 0.9,
                scores: json!({}),
                model_id: "m".into(),
                backend: "lexical".into(),
                probability: 0.9,
                disagreement: false,
                created_at: a.at,
            },
            &Sampling::default(),
        );
        store
            .insert_answer_trace(&trace, std::slice::from_ref(&record), &message)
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
        store.insert_exposures(&trace.id, &exposures).unwrap();
        record.id
    }

    fn label(&self, claim: &str) {
        self.sql()
            .execute(
                "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic,
                 votes, blind_votes, champion_supported, run_id, updated_at)
                 VALUES (?1, 'trusted', 1, 0.99, 0.98, 2, 2, 1, 'r', 1)",
                [claim],
            )
            .unwrap();
    }

    fn judge(&self, claim: &str) {
        let db = self.sql();
        db.execute(
            "INSERT OR IGNORE INTO labellers (id, principal, created_at) VALUES ('r', 'r', 1)",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode,
             stream, shown, created_at)
             VALUES ('j' || ?1, ?1, 'r', 'supported', 'human', 'blind', 'audit', '{}', ?2)",
            rusqlite::params![claim, lumen_core::now_ms()],
        )
        .unwrap();
    }

    fn seed(&self, answer: impl Fn(usize) -> Answered, each: impl Fn(&Self, usize, &str)) {
        let mut held = Vec::new();
        for n in 0..140 {
            let claim = self.trace(answer(n));
            each(self, n, &claim);
            if n >= 60 {
                held.push(claim);
            }
        }
        self.sql()
            .execute(
                "INSERT INTO holdouts (id, scope, claim_ids, query_budget) VALUES ('h', ?1, ?2, 20)",
                rusqlite::params![self.scope(), serde_json::to_string(&held).unwrap()],
            )
            .unwrap();
    }

    fn judged_now(&self, n: usize) {
        let claim = self.trace(Answered {
            at: lumen_core::now_ms(),
            ..answered(n)
        });
        self.label(&claim);
        self.judge(&claim);
    }

    fn collection_gets_worse(&self) {
        let store = &self.engine.store;
        let now = lumen_core::now_ms();
        for n in 0..80 {
            let trace: TraceRecord = serde_json::from_value(json!({
                "id": format!("wrong-{n}"), "collection_id": "kb", "index_id": null,
                "kind": "verify", "origin": "api", "query": "", "answer": null,
                "abstained": false, "confidence": null, "coverage": null, "top_score": null,
                "generator": null, "timings": StageTimings::default(), "hits": [],
                "sources": [], "claims": [], "abstain": null, "status": null,
                "shown_answer": null, "created_at": now
            }))
            .unwrap();
            let mut claim = ClaimRecord::new(
                ClaimDraft {
                    trace_id: trace.id.clone(),
                    collection_id: trace.collection_id.clone(),
                    sentence_index: 0,
                    claim_text: format!("Wrong claim {n}."),
                    evidence: vec![ClaimEvidence::new("d", None, 0, 5, "value")],
                    verdict: "supported".into(),
                    score: 0.99,
                    scores: json!({ "fast": { "cut": 0.5 } }),
                    model_id: "m".into(),
                    backend: "fast".into(),
                    probability: 0.99,
                    disagreement: false,
                    created_at: now,
                },
                &Sampling::default(),
            );
            claim.audit_p = 1.0;
            store
                .insert_trace_with_claims(&trace, std::slice::from_ref(&claim))
                .unwrap();
            self.label(&claim.id);
        }
        self.sql()
            .execute(
                "UPDATE claim_labels SET supported = 0 WHERE claim_id IN
                 (SELECT id FROM claims WHERE trace_id LIKE 'wrong-%')",
                [],
            )
            .unwrap();
        let reports = store.learn(&LearnSettings::default(), now).unwrap();
        assert!(reports.iter().any(|r| r.rolled_back));
        let learned = store
            .project_learned(LOCAL_WORKSPACE, &self.project)
            .unwrap();
        assert_eq!(learned.alarm.unwrap().at, now);
    }

    async fn update(&self) -> Vec<Value> {
        let settings = LearnSettings {
            noise: 0.0,
            ..LearnSettings::default()
        };
        lumen_server::rerank::update(&self.engine, &settings)
            .await
            .unwrap()
            .into_iter()
            .filter(|r| r["scope"] == json!(self.scope()))
            .collect()
    }

    fn age_the_shadow(&self) {
        self.sql()
            .execute(
                "UPDATE artefacts SET status_at = 0 WHERE kind = 'reranker' AND status = 'shadow'",
                [],
            )
            .unwrap();
    }

    fn rows(&self) -> Vec<(PromotionAction, f64, f64)> {
        self.engine
            .store
            .promotions(LOCAL_WORKSPACE, &self.project)
            .unwrap()
            .into_iter()
            .map(|p| (p.action, p.score_before, p.score_after))
            .collect()
    }

    fn champion(&self) -> Option<String> {
        self.engine
            .store
            .champion_artefact(&self.scope(), RERANKER)
            .unwrap()
            .map(|a| a.id)
    }

    fn undo(&self, champion: &str) {
        self.engine
            .store
            .undo_project_ranking(
                LOCAL_WORKSPACE,
                &self.project,
                champion,
                "erin",
                lumen_core::now_ms(),
            )
            .unwrap();
    }

    fn plant(&self, scope: &str, label: &str, strength: f64) -> String {
        let store = &self.engine.store;
        store
            .promote_artefact(
                &NewArtefact {
                    kind: RERANKER,
                    scope,
                    base_model: "fused",
                    train_labels_hash: label,
                    payload: against_rank(strength),
                    gate_report: None,
                },
                1,
            )
            .unwrap();
        store
            .champion_artefact(scope, RERANKER)
            .unwrap()
            .unwrap()
            .id
    }

    fn use_planted(&self, label: &str, strength: f64) -> String {
        let champion = self.plant(&self.scope(), label, strength);
        self.engine
            .store
            .record_promotion(
                LOCAL_WORKSPACE,
                &self.project,
                &NewPromotion {
                    artefact_id: champion.clone(),
                    action: PromotionAction::Promoted,
                    score_before: 0.1,
                    score_after: 0.9,
                },
                "lumen",
            )
            .unwrap();
        champion
    }
}

fn desk_in(engine: Arc<Engine>, project: String, dir: Option<tempfile::TempDir>) -> Desk {
    let conversation = engine
        .store
        .create_conversation(LOCAL_WORKSPACE, &project, "cache", "erin")
        .unwrap()
        .id;
    Desk {
        engine,
        project,
        conversation,
        _dir: dir,
    }
}

fn desk(ranking: bool) -> Desk {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_at(dir.path(), ranking);
    let new = NewProject {
        name: "p".into(),
        ..Default::default()
    };
    let project = engine
        .store
        .create_project(LOCAL_WORKSPACE, &new, "erin")
        .unwrap()
        .id;
    desk_in(engine, project, Some(dir))
}

fn seeded_with(ranking: bool, answer: impl Fn(usize) -> Answered) -> Desk {
    let desk = desk(ranking);
    desk.seed(answer, |desk, _, claim| desk.label(claim));
    desk
}

async fn promoted() -> Desk {
    let desk = seeded_with(true, answered);
    let staged = desk.update().await;
    assert_eq!(staged[0]["report"]["staged"], true, "{staged:?}");
    desk.age_the_shadow();
    let finished = desk.update().await;
    assert_eq!(finished[0]["report"]["passed"], true, "{finished:?}");
    desk
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_order_is_tested_watched_and_promoted_with_one_row_and_its_scores() {
    let desk = seeded_with(true, answered);
    let staged = desk.update().await;
    assert_eq!(staged[0]["report"]["staged"], true, "{staged:?}");
    assert_eq!(desk.champion(), None);
    assert!(desk.rows().is_empty());
    assert!(desk.engine.store.reranker_shadows().unwrap().is_empty());

    desk.age_the_shadow();
    let finished = desk.update().await;
    assert_eq!(finished[0]["report"]["gates"][0]["name"], "G5_shadow");
    assert!(desk.champion().is_some());
    let rows = desk.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, PromotionAction::Promoted);
    assert!(rows[0].2 > rows[0].1, "{rows:?}");
    assert_eq!(desk.engine.store.champion_weights("kb").unwrap(), None);
    assert_eq!(desk.count("learn_events"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_flag_off_stages_no_project_order() {
    let desk = seeded_with(false, answered);
    assert!(desk.update().await.is_empty());
    assert_eq!(desk.count("artefacts"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_planted_bad_change_is_refused() {
    let desk = seeded_with(true, |n| Answered {
        cited: if n >= 60 { 0 } else { 2 },
        ..answered(n)
    });
    let reports = desk.update().await;
    assert_eq!(reports[0]["report"]["passed"], false, "{reports:?}");
    assert_eq!(desk.count("artefacts"), 0);
    assert!(desk.rows().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_question_over_the_same_passages_counts_once_and_promotes_nothing() {
    let desk = seeded_with(true, |n| Answered {
        chunks: 1,
        ..answered(n)
    });
    assert!(desk.update().await.is_empty());
    assert_eq!(desk.count("artefacts"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_champion_that_changed_during_the_watch_refuses_the_promotion() {
    let desk = seeded_with(true, answered);
    desk.update().await;
    desk.plant(&scope_of(Some("kb")), "newer", 1.0);
    desk.age_the_shadow();
    let finished = desk.update().await;
    assert_eq!(finished[0]["report"]["passed"], false, "{finished:?}");
    assert_eq!(desk.champion(), None);
    assert!(desk.rows().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_deleted_while_its_order_is_watched_gets_no_promotion() {
    let desk = seeded_with(true, answered);
    desk.update().await;
    desk.age_the_shadow();
    let store = &desk.engine.store;
    let shadow = store.project_shadow(&desk.project).unwrap().unwrap();
    store
        .delete_project(LOCAL_WORKSPACE, &desk.project)
        .unwrap();
    let verdict = ProjectVerdict {
        promote: true,
        score_before: 0.0,
        score_after: 1.0,
    };
    assert!(
        !store
            .finish_project_shadow(&shadow, verdict, lumen_core::now_ms())
            .unwrap()
    );
    assert_eq!(desk.count("artefacts") + desk.count("champions"), 0);
    assert!(desk.update().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_erased_project_leaves_no_order_behind() {
    let desk = promoted().await;
    let store = &desk.engine.store;
    let held = store
        .project_holdings(LOCAL_WORKSPACE, &desk.project)
        .unwrap();
    store
        .begin_project_erasure(LOCAL_WORKSPACE, &desk.project, &held.name, &[], &held.seen)
        .unwrap();
    desk.engine.finish_erasing(&desk.project).await.unwrap();
    for table in ["artefacts", "champions", "holdouts"] {
        assert_eq!(desk.count(table), 0, "{table}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn forgetting_an_answer_the_order_learned_from_withdraws_it() {
    let desk = seeded_with(true, answered);
    let first: String = desk
        .sql()
        .query_row("SELECT id FROM claims WHERE trace_id = 't0'", [], |r| {
            r.get(0)
        })
        .unwrap();
    desk.judge(&first);
    desk.update().await;
    desk.age_the_shadow();
    desk.update().await;
    assert!(desk.champion().is_some());
    desk.engine
        .store
        .forget_trace("t0", lumen_core::now_ms())
        .unwrap()
        .unwrap();
    assert_eq!(desk.champion(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn after_an_undo_nothing_is_staged_until_enough_new_evidence_has_come_in() {
    let desk = promoted().await;
    desk.undo(&desk.champion().unwrap());
    assert_eq!(desk.champion(), None);
    let rows = desk.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1], (PromotionAction::Undone, rows[0].2, rows[0].1));
    assert!(desk.update().await.is_empty());

    std::thread::sleep(std::time::Duration::from_millis(5));
    for n in 200..230 {
        desk.judged_now(n);
    }
    std::thread::sleep(std::time::Duration::from_millis(5));
    assert!(!desk.update().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_trial_ended_by_the_alarm_needs_enough_new_evidence_to_come_back() {
    let pause = || std::thread::sleep(std::time::Duration::from_millis(5));
    let desk = seeded_with(true, answered);
    assert_eq!(desk.update().await[0]["report"]["staged"], true);
    desk.collection_gets_worse();
    let trial = desk.engine.store.project_shadow(&desk.project).unwrap();
    assert!(trial.is_none());
    assert!(desk.rows().is_empty());

    pause();
    desk.judged_now(200);
    pause();
    assert!(desk.update().await.is_empty());

    for n in 201..230 {
        desk.judged_now(n);
    }
    pause();
    assert!(!desk.update().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_computed_before_an_alarm_is_not_tried_after_it() {
    let desk = seeded_with(true, answered);
    let store = &desk.engine.store;
    let stale = store
        .project_candidate(&desk.project, lumen_core::now_ms())
        .unwrap()
        .unwrap();
    desk.collection_gets_worse();
    let now = lumen_core::now_ms();
    assert!(!store.stage_project_ranking(&stale, json!({}), now).unwrap());
    assert!(store.project_shadow(&desk.project).unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewers_clicks_and_clicks_without_exploration_teach_a_project_nothing() {
    let candidate = |by_viewer: i64, explored: i64| {
        let desk = desk(true);
        desk.seed(answered, |desk, n, _| {
            desk.sql()
                .execute("UPDATE retrieval_exposures SET explored = 1", [])
                .unwrap();
            desk.sql()
                .execute(
                    "INSERT INTO signals (id, trace_id, chunk_id, kind, position, explored,
                     created_at, by_viewer)
                     VALUES ('s' || ?1, 't' || ?1, 'c' || ?1 || '-0', 'open_source', 0, ?2, 1, ?3)",
                    rusqlite::params![n, explored, by_viewer],
                )
                .unwrap();
        });
        desk.engine
            .store
            .project_candidate(&desk.project, lumen_core::now_ms())
            .unwrap()
            .is_some()
    };
    assert!(candidate(0, 1));
    assert!(!candidate(1, 1));
    assert!(!candidate(0, 0));
}

async fn indexed(engine: &Arc<Engine>) {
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
}

async fn served(engine: &Arc<Engine>, project: Option<&str>) -> (String, Vec<String>) {
    let request = RetrieveRequest {
        collection: "docs".into(),
        query: "Who owns a value in a Rust program?".into(),
        project: project.map(Into::into),
        ..RetrieveRequest::default()
    };
    let found = engine.retrieve(&request).await.unwrap();
    let mut passages: Vec<String> = found.hits.iter().map(|h| h.chunk.id.clone()).collect();
    passages.sort();
    (
        serde_json::to_string(&(&found.hits, &found.sources)).unwrap(),
        passages,
    )
}

fn key(engine: &Engine, name: &str, role: Role, group: &str) -> String {
    let key = lumen_server::api::guard::generate_key();
    let hash = lumen_server::api::guard::hash_key(&key);
    engine
        .store
        .insert_api_key(name, &key[..12], &hash, &[group.into()], Some(role))
        .unwrap();
    key
}

async fn call(
    engine: &Arc<Engine>,
    key: Option<&str>,
    method: &str,
    uri: &str,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(key) = key {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn owned_by(engine: &Arc<Engine>, key: &str) -> Desk {
    let (status, made) = call(
        engine,
        Some(key),
        "POST",
        "/v1/projects",
        json!({ "name": "mine" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    desk_in(engine.clone(), made["id"].as_str().unwrap().into(), None)
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_serves_what_was_served_before_byte_for_byte_and_only_an_editor_may_ask() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_at(dir.path(), true);
    indexed(&engine).await;
    let ann = key(&engine, "ann", Role::Editor, "team");
    let bob = key(&engine, "bob", Role::Editor, "team");
    let viewer = key(&engine, "ann", Role::Reader, "*");
    let desk = owned_by(&engine, &ann).await;

    let before = served(&engine, Some(&desk.project)).await;
    assert_eq!(before, served(&engine, None).await);
    let champion = desk.use_planted("planted", 100.0);
    let learned = served(&engine, Some(&desk.project)).await;
    assert_ne!(learned.0, before.0);
    assert_eq!(learned.1, before.1);
    assert_eq!(served(&engine, None).await, before);

    let uri = format!("/v1/projects/{}/ranking/undo", desk.project);
    let wanted = json!({ "champion": champion });
    let post = |key: Option<&str>, uri: &str, body: Value| {
        let (engine, key, uri) = (engine.clone(), key.map(String::from), uri.to_string());
        async move { call(&engine, key.as_deref(), "POST", &uri, body).await }
    };
    let (status, _) = post(Some(&viewer), &uri, wanted.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = post(None, &uri, wanted.clone()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, theirs) = post(Some(&bob), &uri, wanted.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let absent = "/v1/projects/nothing/ranking/undo";
    let (status, missing) = post(Some(&bob), absent, wanted.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        theirs.to_string().replace(&desk.project, "nothing"),
        missing.to_string()
    );
    let (status, _) = post(Some(&ann), &uri, json!({ "champion": "older" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(desk.champion().as_deref(), Some(champion.as_str()));
    assert_eq!(desk.rows().len(), 1);

    let (status, undone) = post(Some(&ann), &uri, wanted.clone()).await;
    assert_eq!(status, StatusCode::OK, "{undone}");
    assert_eq!(served(&engine, Some(&desk.project)).await, before);
    let (status, _) = post(Some(&ann), &uri, wanted).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(desk.rows().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_returns_to_the_order_before_and_never_skips_one() {
    let desk = desk(true);
    let first = desk.use_planted("first", 100.0);
    let second = desk.use_planted("second", 5.0);
    desk.undo(&second);
    assert_eq!(desk.champion(), Some(first));
}

#[tokio::test(flavor = "multi_thread")]
async fn learning_off_leaves_retrieval_as_it_was_even_with_a_project_order_stored() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_at(dir.path(), false);
    indexed(&engine).await;
    let ann = key(&engine, "ann", Role::Editor, "team");
    let desk = owned_by(&engine, &ann).await;
    let before = served(&engine, None).await;
    desk.use_planted("planted", 100.0);
    assert_eq!(served(&engine, Some(&desk.project)).await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_order_is_not_listed_with_what_the_collections_learned() {
    let desk = desk(true);
    desk.use_planted("planted", 100.0);
    let (status, listed) = call(
        &desk.engine,
        None,
        "GET",
        "/v1/learn/artefacts",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed["artefacts"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_switched_off_is_not_looked_at_and_its_shadow_is_not_promoted() {
    let desk = seeded_with(true, answered);
    let store = &desk.engine.store;
    let now = lumen_core::now_ms();
    let candidate = store
        .project_candidate(&desk.project, now)
        .unwrap()
        .unwrap();
    store
        .set_project_learning(LOCAL_WORKSPACE, &desk.project, false, now)
        .unwrap();
    assert!(!store.ranked_projects().unwrap().contains(&desk.project));
    assert!(
        !store
            .stage_project_ranking(&candidate, json!({}), now)
            .unwrap()
    );
    store
        .set_project_learning(LOCAL_WORKSPACE, &desk.project, true, now)
        .unwrap();
    assert!(
        !store
            .stage_project_ranking(&candidate, json!({}), now)
            .unwrap()
    );

    assert_eq!(desk.update().await[0]["report"]["staged"], true);
    desk.age_the_shadow();
    store
        .set_project_learning(LOCAL_WORKSPACE, &desk.project, false, now)
        .unwrap();
    assert!(desk.update().await.is_empty());
    assert_eq!(desk.champion(), None);
    assert!(desk.rows().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_reset_the_same_answers_teach_nothing_again() {
    let desk = promoted().await;
    let store = &desk.engine.store;
    let now = lumen_core::now_ms();
    assert_eq!(desk.count("holdouts"), 1);
    store
        .reset_project_learning(LOCAL_WORKSPACE, &desk.project, now)
        .unwrap();
    assert_eq!(desk.count("holdouts"), 0);
    assert!(
        store
            .project_candidate(&desk.project, now)
            .unwrap()
            .is_none()
    );
    assert!(desk.update().await.is_empty());
    assert_eq!(desk.champion(), None);
    assert!(desk.rows().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_computed_before_a_reset_is_not_tried_after_it() {
    let desk = seeded_with(true, answered);
    let store = &desk.engine.store;
    let now = lumen_core::now_ms();
    let stale = store
        .project_candidate(&desk.project, now)
        .unwrap()
        .unwrap();
    store
        .reset_project_learning(LOCAL_WORKSPACE, &desk.project, now)
        .unwrap();
    assert!(!store.stage_project_ranking(&stale, json!({}), now).unwrap());
    assert_eq!(desk.count("artefacts"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_trial_judged_before_a_switch_or_a_reset_is_not_promoted_after_it() {
    let turn = |desk: &Desk, enabled: bool, at: i64| {
        desk.engine
            .store
            .set_project_learning(LOCAL_WORKSPACE, &desk.project, enabled, at)
            .unwrap();
    };
    for change in ["off", "off and on", "reset"] {
        let desk = seeded_with(true, answered);
        assert_eq!(desk.update().await[0]["report"]["staged"], true);
        desk.age_the_shadow();
        let store = &desk.engine.store;
        let judged = store.project_shadow(&desk.project).unwrap().unwrap();
        let now = lumen_core::now_ms();
        match change {
            "reset" => store
                .reset_project_learning(LOCAL_WORKSPACE, &desk.project, now)
                .unwrap(),
            "off" => turn(&desk, false, now),
            _ => {
                turn(&desk, false, now);
                turn(&desk, true, now + 1);
            }
        }
        let verdict = ProjectVerdict {
            promote: true,
            score_before: 0.0,
            score_after: 1.0,
        };
        let promoted = store
            .finish_project_shadow(&judged, verdict, now + 2)
            .unwrap();
        assert!(!promoted, "{change}");
        assert_eq!(desk.champion(), None, "{change}");
        assert!(desk.rows().is_empty(), "{change}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_trial_does_not_count_answers_given_while_learning_was_off() {
    let desk = seeded_with(true, answered);
    assert_eq!(desk.update().await[0]["report"]["staged"], true);
    desk.age_the_shadow();
    let store = &desk.engine.store;
    let answers = || {
        let shadow = store.project_shadow(&desk.project).unwrap().unwrap();
        shadow.answers
    };
    assert_eq!(answers(), 140);
    for (enabled, at) in [(false, 50), (true, 99)] {
        store
            .set_project_learning(LOCAL_WORKSPACE, &desk.project, enabled, at)
            .unwrap();
    }
    assert_eq!(answers(), 90);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_caller_who_does_not_show_who_it_is_can_neither_switch_nor_reset() {
    let desk = desk(true);
    let champion = desk.use_planted("planted", 100.0);
    let learned = format!("/v1/projects/{}/learned", desk.project);
    let switch = format!("{learned}/enabled");
    for (method, uri, body) in [
        ("PUT", &switch, json!({ "enabled": false })),
        ("DELETE", &learned, Value::Null),
    ] {
        let (status, told) = call(&desk.engine, None, method, uri, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {told}");
        assert!(told.to_string().contains("show who it is"), "{told}");
    }
    let (status, told) = call(&desk.engine, None, "GET", &learned, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{told}");
    assert_eq!(told["enabled"], true);
    assert_eq!(desk.champion(), Some(champion));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_reads_switches_and_resets_and_the_order_served_follows() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine_at(dir.path(), true);
    indexed(&engine).await;
    let ann = key(&engine, "ann", Role::Editor, "team");
    let bob = key(&engine, "bob", Role::Editor, "team");
    let viewer = key(&engine, "ann", Role::Reader, "*");
    let desk = owned_by(&engine, &ann).await;
    let plain = served(&engine, Some(&desk.project)).await;
    let champion = desk.use_planted("planted", 100.0);
    let ordered = served(&engine, Some(&desk.project)).await;
    assert_ne!(ordered, plain);

    let learned = format!("/v1/projects/{}/learned", desk.project);
    let switch = format!("{learned}/enabled");
    let off = json!({ "enabled": false });
    let ask = |key: &str, method: &'static str, uri: &str, body: Value| {
        let (engine, key, uri) = (engine.clone(), key.to_string(), uri.to_string());
        async move { call(&engine, Some(&key), method, &uri, body).await }
    };
    for (method, uri, body) in [
        ("GET", &learned, Value::Null),
        ("PUT", &switch, off.clone()),
        ("DELETE", &learned, Value::Null),
    ] {
        let (status, _) = ask(&bob, method, uri, body.clone()).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method}");
        let (status, _) = call(&engine, None, method, uri, body.clone()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method}");
        if method != "GET" {
            let (status, _) = ask(&viewer, method, uri, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method}");
        }
    }

    let (status, told) = ask(&ann, "GET", &learned, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{told}");
    assert_eq!(told["available"], true);
    assert_eq!(told["enabled"], true);
    assert_eq!(told["changes"][0]["order_id"], json!(champion));
    assert_eq!(told["changes"][0]["action"], "promoted");
    assert_eq!(told["changes"][0]["can_undo"], true);

    let (status, told) = ask(&ann, "PUT", &switch, off).await;
    assert_eq!(status, StatusCode::OK, "{told}");
    assert_eq!(told["enabled"], false);
    assert_eq!(served(&engine, Some(&desk.project)).await, plain);
    let (_, told) = ask(&ann, "PUT", &switch, json!({ "enabled": true })).await;
    assert_eq!(told["enabled"], true);
    assert_eq!(served(&engine, Some(&desk.project)).await, ordered);
    let (status, _) = ask(&ann, "PUT", &switch, json!({ "on": true })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, told) = ask(&ann, "DELETE", &learned, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{told}");
    assert_eq!(told["changes"], json!([]));
    assert_eq!(served(&engine, Some(&desk.project)).await, plain);
    let (status, _) = ask(
        &ann,
        "POST",
        &format!("/v1/projects/{}/ranking/undo", desk.project),
        json!({ "champion": champion }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    engine
        .store
        .delete_project(LOCAL_WORKSPACE, &desk.project)
        .unwrap();
    for (method, uri, body) in [
        ("GET", &learned, Value::Null),
        ("PUT", &switch, json!({ "enabled": false })),
        ("DELETE", &learned, Value::Null),
    ] {
        let (status, told) = ask(&ann, method, uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {told}");
    }
}
