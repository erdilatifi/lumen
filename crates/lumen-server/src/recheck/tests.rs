use std::path::Path;
use std::sync::Mutex;
use std::sync::mpsc;

use lumen_core::config::PipelineConfig;
use lumen_core::events::StageTimings;
use lumen_core::lexical::LexicalVerifier;
use lumen_core::types::{Collection, DocKind, SourceDoc};
use lumen_store::{Support, TraceRecord};
use serde_json::json;
use tokio::sync::oneshot;

use super::*;
use crate::background::{self, Machine, Running};
use crate::config::{ConsolidationConfig, ServerConfig};

const SEATS: &str = "The basic plan includes two seats.";
const PRICES: &str = "# Prices\n\nThe basic plan includes two seats. Parcels leave at noon.\n";
const MORE_SEATS: &str = "# Prices\n\nThe basic plan includes nine seats. Parcels leave at noon.\n";
const ELSEWHERE: &str = "# Prices\n\nOur offers changed in spring. Parcels leave at noon.\n\n## Plans\n\nEvery plan is paid monthly. The basic plan includes two seats.\n";

struct Desktop;

impl Machine for Desktop {
    fn on_battery(&self) -> bool {
        false
    }

    fn free_mb(&self) -> Option<u64> {
        Some(1 << 20)
    }
}

fn open(dir: &Path, check_again: bool) -> Arc<Engine> {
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
        rate_per_minute: 6000,
        latency_budget_ms: 20_000,
        no_llm: true,
        verify_open: false,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling: Default::default(),
        capture_verify: false,
        retention_days: 90,
        review: Default::default(),
        consolidation: ConsolidationConfig {
            nightly: false,
            min_free_mb: 0,
            check_again,
            ..Default::default()
        },
    })
    .unwrap()
}

fn engine(dir: &Path, check_again: bool) -> (Arc<Engine>, Collection) {
    let engine = open(dir, check_again);
    let collection = engine
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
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

struct Answer<'a> {
    id: &'a str,
    question: &'a str,
    created_at: i64,
}

fn answered(engine: &Engine, collection: &Collection, answer: &Answer) -> String {
    let documents = engine.store.documents(&collection.id).unwrap();
    let document = documents.iter().find(|d| d.uri == "prices.md").unwrap();
    let text = engine.store.document_text(&document.id).unwrap().unwrap();
    let start = text[..text.find(SEATS).unwrap()].chars().count();
    let trace: TraceRecord = serde_json::from_value(json!({
        "id": answer.id, "collection_id": collection.id, "index_id": null, "kind": "answer",
        "origin": "api", "query": answer.question, "answer": SEATS, "timings": StageTimings::default(),
        "confidence": null, "coverage": null, "top_score": null, "generator": null, "abstained": false,
        "status": "verified", "abstain": null, "shown_answer": null, "hits": [], "sources": [],
        "claims": [{ "sentence_index": 0, "sentence": format!("{SEATS} [S1]"), "start": 0, "end": 1,
            "cited": ["S1"], "verdict": "supported", "score": 1.0,
            "evidence": [{ "source_tag": "S1", "document_id": document.id,
                "revision": document.revision, "start": start, "end": start + SEATS.chars().count(),
                "text": SEATS, "score": 1.0 }] }],
        "created_at": answer.created_at
    }))
    .unwrap();
    let records = crate::capture::answer_claims(
        &trace,
        "lexical",
        "verifier:lexical",
        &Default::default(),
        &Default::default(),
    );
    engine
        .store
        .insert_trace_with_claims(&trace, &records)
        .unwrap();
    records[0].id.clone()
}

fn seats(engine: &Engine, collection: &Collection) -> String {
    let answer = Answer {
        id: "a1",
        question: "How many seats are there?",
        created_at: 1,
    };
    answered(engine, collection, &answer)
}

fn support(engine: &Engine, claim: &str) -> Support {
    engine.store.support(LOCAL_WORKSPACE, claim).unwrap()
}

fn working(engine: &Arc<Engine>) -> Running {
    background::spawn(engine.clone(), vec![Arc::new(Recheck)], Arc::new(Desktop))
}

fn finished(engine: &Engine) -> bool {
    let jobs = engine.store.jobs(1000).unwrap();
    let mut ours = jobs.iter().filter(|j| j.kind.contains(RECHECK)).peekable();
    ours.peek().is_some() && ours.all(|j| j.status == "succeeded")
}

struct Gated {
    asked: Mutex<Option<oneshot::Sender<()>>>,
    go_on: Mutex<mpsc::Receiver<()>>,
}

impl Verifier for Gated {
    fn id(&self) -> &str {
        "lexical"
    }

    fn entailment(&self, claim: &str, premises: &[String]) -> Result<Vec<f32>> {
        let scores = LexicalVerifier.entailment(claim, premises);
        if let Some(asked) = self.asked.lock().unwrap().take() {
            asked.send(()).unwrap();
            self.go_on.lock().unwrap().recv().unwrap();
        }
        scores
    }
}

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..800 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("not within 20 s: {what}");
}

#[tokio::test]
async fn a_sentence_that_the_new_text_no_longer_supports_is_withdrawn() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path(), true);
    write(&engine, &docs, "prices.md", PRICES).await;
    let claim = seats(&engine, &docs);
    write(&engine, &docs, "prices.md", MORE_SEATS).await;
    assert_eq!(support(&engine, &claim), Support::NeedsCheck);

    let watching = watch(engine.clone());
    let running = working(&engine);
    until("withdrawn", || {
        support(&engine, &claim) == Support::Withdrawn
    })
    .await;
    watching.abort();
    running.stop().await;
}

#[tokio::test]
async fn a_fact_that_moved_inside_the_document_is_found_and_linked_again() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path(), true);
    write(&engine, &docs, "prices.md", PRICES).await;
    let claim = seats(&engine, &docs);
    write(&engine, &docs, "prices.md", MORE_SEATS).await;
    write(&engine, &docs, "prices.md", ELSEWHERE).await;
    assert_eq!(support(&engine, &claim), Support::NeedsCheck);

    let watching = watch(engine.clone());
    let running = working(&engine);
    until("supported", || {
        support(&engine, &claim) == Support::Supported
    })
    .await;
    watching.abort();
    running.stop().await;

    let places = engine.store.claim_places(LOCAL_WORKSPACE, &claim).unwrap();
    let start = ELSEWHERE.find(SEATS).unwrap();
    assert!(
        places
            .iter()
            .any(|p| p.start <= start && p.end >= start + SEATS.len()),
        "{places:?}"
    );
}

#[tokio::test]
async fn a_change_after_the_check_is_checked_as_its_own_change() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path(), true);
    write(&engine, &docs, "prices.md", PRICES).await;
    let claim = seats(&engine, &docs);
    write(&engine, &docs, "prices.md", ELSEWHERE).await;

    let watching = watch(engine.clone());
    let running = working(&engine);
    until("supported", || {
        support(&engine, &claim) == Support::Supported
    })
    .await;
    write(&engine, &docs, "prices.md", MORE_SEATS).await;
    until("withdrawn", || {
        support(&engine, &claim) == Support::Withdrawn
    })
    .await;
    watching.abort();
    running.stop().await;
}

#[tokio::test]
async fn work_left_by_a_stopped_server_is_done_by_the_next_one() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path(), true);
    write(&engine, &docs, "prices.md", PRICES).await;
    let claims: Vec<String> = (0..201)
        .map(|i| {
            let answer = Answer {
                id: &format!("a{i}"),
                question: "How many seats are there?",
                created_at: i,
            };
            answered(&engine, &docs, &answer)
        })
        .collect();
    write(&engine, &docs, "prices.md", MORE_SEATS).await;

    let watching = watch(engine.clone());
    let running = working(&engine);
    until("one change is done", || finished(&engine)).await;
    assert_eq!(support(&engine, &claims[0]), Support::NeedsCheck);
    for claim in &claims[1..] {
        assert_eq!(support(&engine, claim), Support::Withdrawn);
    }
    let events = engine.store.last_verdict_event().unwrap();
    watching.abort();

    let restarted = watch(engine.clone());
    until("the rest is done", || {
        support(&engine, &claims[0]) == Support::Withdrawn
    })
    .await;
    restarted.abort();
    running.stop().await;
    assert_eq!(engine.store.last_verdict_event().unwrap(), events + 1);
}

#[tokio::test]
async fn a_question_about_the_past_and_a_removed_document_keep_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path(), true);
    write(&engine, &docs, "prices.md", PRICES).await;
    let past = Answer {
        id: "past",
        question: "How many seats were there in 2020?",
        created_at: 2,
    };
    let past = answered(&engine, &docs, &past);
    let now = seats(&engine, &docs);
    write(&engine, &docs, "prices.md", MORE_SEATS).await;

    let watching = watch(engine.clone());
    let running = working(&engine);
    until("one change is done", || finished(&engine)).await;
    watching.abort();
    running.stop().await;
    assert_eq!(support(&engine, &now), Support::Withdrawn);
    let verdict = engine.store.verdict(LOCAL_WORKSPACE, &past).unwrap();
    assert_eq!(verdict.unwrap().state, VerdictState::Dirty);
}

#[tokio::test]
async fn a_server_checks_again_only_when_it_is_switched_on() {
    for (check_again, expected) in [(false, Support::NeedsCheck), (true, Support::Withdrawn)] {
        let dir = tempfile::tempdir().unwrap();
        let (engine, docs) = engine(dir.path(), check_again);
        write(&engine, &docs, "prices.md", PRICES).await;
        let claim = seats(&engine, &docs);
        write(&engine, &docs, "prices.md", MORE_SEATS).await;
        let mut works: Vec<Arc<dyn background::Work>> = Vec::new();
        assert_eq!(start(&engine, &mut works), check_again);
        let running = background::spawn(engine.clone(), works, Arc::new(Desktop));
        if check_again {
            until("withdrawn", || support(&engine, &claim) == expected).await;
        }
        running.stop().await;
        assert_eq!(support(&engine, &claim), expected);
        assert_eq!(finished(&engine), check_again);
    }
    assert!(!ConsolidationConfig::default().check_again);
}

#[tokio::test]
async fn a_change_during_the_check_is_not_covered_by_its_result() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, docs) = engine(dir.path(), true);
    write(&engine, &docs, "prices.md", PRICES).await;
    let claim = seats(&engine, &docs);
    write(&engine, &docs, "prices.md", MORE_SEATS).await;

    let (asked, was_asked) = oneshot::channel();
    let (go_on, may_go_on) = mpsc::channel();
    let checker = Checker {
        verifier: Arc::new(Gated {
            asked: Mutex::new(Some(asked)),
            go_on: Mutex::new(may_go_on),
        }),
        ..Checker::load(&engine, &docs.id).await.unwrap()
    };
    let document = engine.store.documents(&docs.id).unwrap().remove(0).id;
    let waiting = claims_to_check(&engine, &document).unwrap().remove(0);
    let checking = tokio::task::spawn_blocking(move || checker.check_again(&waiting));
    was_asked.await.unwrap();
    write(&engine, &docs, "prices.md", ELSEWHERE).await;
    go_on.send(()).unwrap();
    checking.await.unwrap().unwrap();
    assert_eq!(support(&engine, &claim), Support::NeedsCheck);

    let watching = watch(engine.clone());
    let running = working(&engine);
    until("supported", || {
        support(&engine, &claim) == Support::Supported
    })
    .await;
    watching.abort();
    running.stop().await;
}

#[tokio::test]
async fn a_check_stopped_in_the_middle_is_finished_after_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let (first, docs) = engine(dir.path(), true);
    write(&first, &docs, "prices.md", PRICES).await;
    let now = now_ms();
    let [older, newer] = [("a1", now - 1), ("a2", now)].map(|(id, created_at)| {
        let answer = Answer {
            id,
            question: "How many seats are there?",
            created_at,
        };
        answered(&first, &docs, &answer)
    });
    write(&first, &docs, "prices.md", MORE_SEATS).await;
    queue_changes(&first, 0).unwrap();

    let permits = first.verify_permits.clone();
    let all = u32::try_from(permits.available_permits()).unwrap();
    let held = permits.acquire_many_owned(all).await.unwrap();
    let running = working(&first);
    until("the first sentence waits for its turn", || {
        let jobs = first.store.jobs(1000).unwrap();
        jobs.iter()
            .any(|j| j.message.as_deref() == Some("checking changed sentences"))
    })
    .await;
    first.background.stop();
    drop(held);
    running.stop().await;
    assert_eq!(support(&first, &newer), Support::Withdrawn);
    assert_eq!(support(&first, &older), Support::NeedsCheck);
    assert!(!finished(&first));
    drop(first);

    let second = open(dir.path(), true);
    let running = working(&second);
    until("the rest is done", || {
        support(&second, &older) == Support::Withdrawn
    })
    .await;
    running.stop().await;
}

#[test]
fn a_check_nobody_asked_for_never_reaches_a_hosted_model() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path(), true);
    for (name, set, expected) in [
        ("a", LlmPolicy::RemoteAllowed, LlmPolicy::LocalOnly),
        ("b", LlmPolicy::AskEachTime, LlmPolicy::AskEachTime),
        ("c", LlmPolicy::LocalOnly, LlmPolicy::LocalOnly),
        ("d", LlmPolicy::NoLlm, LlmPolicy::NoLlm),
    ] {
        let docs = engine.store.create_collection(name, set).unwrap();
        assert_eq!(checking_policy(&engine, &docs.id).unwrap(), expected);
    }
}
