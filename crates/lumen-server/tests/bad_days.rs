use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_core::types::{Collection, DocKind, Hit, IndexStatus, LlmPolicy, SourceDoc};
use lumen_ingest::Loaded;
use lumen_server::ingest::IngestReport;
use lumen_server::retrieve::RetrieveRequest;
use lumen_server::{Engine, ServerConfig};
use lumen_store::Job;
use serde_json::{Value, json};
use tower::ServiceExt;

const CHILD_DIR: &str = "LUMEN_BAD_DAYS_DIR";
const CHILD_CASE: &str = "LUMEN_BAD_DAYS_CASE";
const JOB_KEY: &str = "nightly";
const PAGES: usize = 320;
const READ_BEFORE_KILL: usize = 300;
const CHECKER: &str = "nli-deberta-v3-xsmall";
const EMBEDDER: &str = "bge-small-en-v1.5";
const DAY_MS: i64 = 86_400_000;

const HANDBOOK: &[(&str, &str)] = &[
    (
        "refunds.md",
        "# Refunds\n\nRefunds are accepted within thirty days of purchase.",
    ),
    (
        "shipping.md",
        "# Shipping\n\nParcels leave the warehouse on weekdays before noon.",
    ),
    (
        "warranty.md",
        "# Warranty\n\nThe warranty covers manufacturing faults for two years.",
    ),
];

fn open_with(dir: &Path, tweak: impl FnOnce(&mut ServerConfig)) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    let mut config = ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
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
        verify_open: true,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling: Default::default(),
        capture_verify: false,
        retention_days: 90,
        review: Default::default(),
        consolidation: Default::default(),
    };
    tweak(&mut config);
    Engine::new(config).unwrap()
}

fn open(dir: &Path) -> Arc<Engine> {
    open_with(dir, |_| {})
}

fn collection(engine: &Engine) -> Collection {
    match engine.store.collection("docs").unwrap() {
        Some(collection) => collection,
        None => engine
            .store
            .create_collection("docs", LlmPolicy::LocalOnly)
            .unwrap(),
    }
}

fn source(uri: &str, text: &str) -> SourceDoc {
    SourceDoc {
        uri: uri.into(),
        title: uri.into(),
        kind: DocKind::Markdown,
        language: None,
        text: text.into(),
    }
}

fn handbook() -> Vec<SourceDoc> {
    HANDBOOK
        .iter()
        .map(|(uri, text)| source(uri, text))
        .collect()
}

fn revised_handbook() -> Vec<SourceDoc> {
    let mut docs = handbook();
    docs[0].text = docs[0].text.replace("thirty", "ten");
    docs
}

fn word(page: usize) -> String {
    let letter = |n: usize| char::from(b'a' + (n % 26) as u8);
    format!("zq{}{}", letter(page / 26), letter(page))
}

fn pages() -> Vec<SourceDoc> {
    (0..PAGES)
        .map(|i| {
            let word = word(i);
            source(
                &format!("page{i}.md"),
                &format!("# {word}\n\nThe shelf marked {word} holds one crate."),
            )
        })
        .collect()
}

async fn ingest(engine: &Arc<Engine>, docs: Vec<SourceDoc>) -> IngestReport {
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(&collection(engine), docs.into(), &pipeline, |_, _| {})
        .await
        .unwrap()
}

async fn finished(engine: &Engine, id: &str) -> Job {
    let started = Instant::now();
    loop {
        let job = engine.store.job(id).unwrap().unwrap();
        if job.status != "queued" && job.status != "running" {
            return job;
        }
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "{}",
            job.status
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn search(engine: &Arc<Engine>, query: &str, dense: bool, keyword: bool) -> Vec<Hit> {
    let request: RetrieveRequest = serde_json::from_value(json!({
        "collection": "docs",
        "query": query,
        "dense": dense,
        "keyword": keyword,
    }))
    .unwrap();
    engine.retrieve(&request).await.unwrap().hits
}

fn says(hits: &[Hit], words: &str) -> bool {
    hits.iter().any(|h| h.chunk.text.contains(words))
}

fn documents(engine: &Engine) -> usize {
    engine
        .store
        .documents(&collection(engine).id)
        .unwrap()
        .len()
}

fn index_dir(engine: &Engine) -> PathBuf {
    let id = engine
        .default_index(&collection(engine))
        .expect("an index exists");
    engine.config.index_dir(&id)
}

fn database(dir: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(dir.join("lumen.db")).unwrap()
}

fn shift_leases(dir: &Path, by_ms: i64) {
    let db = database(dir);
    for table in ["jobs", "indexes"] {
        db.execute(
            &format!("UPDATE {table} SET heartbeat_at = heartbeat_at + ?1"),
            [by_ms],
        )
        .unwrap();
    }
}

struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn index_in_a_process_and_kill_it(dir: &Path, case: &str) {
    let marker = dir.join("stalled");
    let mut child = Killed(
        Command::new(std::env::current_exe().unwrap())
            .args(["child_indexes_until_it_is_killed", "--exact"])
            .env(CHILD_DIR, dir)
            .env(CHILD_CASE, case)
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let started = Instant::now();
    while !marker.exists() {
        assert_eq!(child.0.try_wait().unwrap(), None, "the indexer exited");
        assert!(started.elapsed() < Duration::from_secs(120), "no stall");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn child_indexes_until_it_is_killed() {
    let Some(dir) = std::env::var_os(CHILD_DIR).map(PathBuf::from) else {
        return;
    };
    let docs: Vec<SourceDoc> = match std::env::var(CHILD_CASE).unwrap().as_str() {
        "first" => pages().into_iter().take(READ_BEFORE_KILL).collect(),
        _ => revised_handbook().into_iter().take(1).collect(),
    };
    let marker = dir.join("stalled");
    let stall = std::iter::from_fn(move || -> Option<Result<SourceDoc, String>> {
        std::fs::write(&marker, b"").unwrap();
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
    let loaded = Loaded {
        total: PAGES,
        docs: Box::new(docs.into_iter().map(Ok).chain(stall)),
        ..Default::default()
    };
    let engine = open(&dir);
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .start_ingest(
            collection(&engine),
            pipeline,
            Some(JOB_KEY),
            |_| async move { Ok(loaded) },
        )
        .unwrap();
    std::future::pending::<()>().await;
}

#[tokio::test]
async fn a_first_indexing_that_is_killed_is_finished_by_running_it_again() {
    let dir = tempfile::tempdir().unwrap();
    index_in_a_process_and_kill_it(dir.path(), "first").await;
    shift_leases(dir.path(), -DAY_MS);

    let engine = open(dir.path());
    let docs = collection(&engine);
    assert_eq!(documents(&engine), READ_BEFORE_KILL);
    let job = engine.store.jobs(10).unwrap().remove(0);
    assert_eq!(job.status, "interrupted");
    let message = job.message.clone().unwrap_or_default();
    assert!(message.contains("run the ingest again"), "{message}");
    let indexes = engine.store.indexes(&docs.id).unwrap();
    assert_eq!(indexes[0].status, IndexStatus::Interrupted);
    let index = engine.index(&indexes[0].id).await.unwrap();
    let left = index.vector.len().await.unwrap();
    assert!((1..PAGES).contains(&left), "{left}");
    assert!(search(&engine, &word(5), false, true).await.is_empty());

    let pipeline = engine.pipeline(None).unwrap();
    let (again, started) = engine
        .start_ingest(docs, pipeline, Some(JOB_KEY), |_| async {
            Ok(Loaded::from(pages()))
        })
        .unwrap();
    assert!(started);
    assert_eq!(again.id, job.id);
    let done = finished(&engine, &again.id).await;
    assert_eq!(done.status, "succeeded", "{:?}", done.message);

    assert_eq!(documents(&engine), PAGES);
    assert_eq!(index.vector.len().await.unwrap(), PAGES);
    for page in [5, READ_BEFORE_KILL - 1, PAGES - 1] {
        let hits = search(&engine, &word(page), false, true).await;
        assert_eq!(hits.len(), 1, "{page}");
        assert_eq!(hits[0].document_uri, format!("page{page}.md"));
    }
    let indexes = engine.store.indexes(&collection(&engine).id).unwrap();
    assert_eq!(indexes.len(), 1);
    assert_eq!(indexes[0].status, IndexStatus::Ready);
}

#[tokio::test]
async fn an_update_that_is_killed_never_answers_with_the_replaced_text() {
    let dir = tempfile::tempdir().unwrap();
    {
        let engine = open(dir.path());
        ingest(&engine, handbook()).await;
        assert!(says(
            &search(&engine, "refunds accepted", true, true).await,
            "thirty days"
        ));
    }
    index_in_a_process_and_kill_it(dir.path(), "update").await;
    shift_leases(dir.path(), -DAY_MS);

    let engine = open(dir.path());
    assert_eq!(documents(&engine), HANDBOOK.len());
    let hits = search(&engine, "refunds accepted thirty days", true, true).await;
    assert!(!says(&hits, "thirty days"), "{hits:?}");

    ingest(&engine, revised_handbook()).await;
    let hits = search(&engine, "refunds accepted", true, true).await;
    assert!(says(&hits, "ten days"), "{hits:?}");
    assert!(!says(&hits, "thirty days"), "{hits:?}");
}

async fn indexed_then_closed(dir: &Path) -> PathBuf {
    let engine = open(dir);
    ingest(&engine, handbook()).await;
    index_dir(&engine)
}

#[tokio::test]
async fn a_removed_keyword_index_is_named_and_is_rebuilt_by_indexing_again() {
    let dir = tempfile::tempdir().unwrap();
    let index = indexed_then_closed(dir.path()).await;
    std::fs::remove_dir_all(index.join("keyword")).unwrap();

    let engine = open(dir.path());
    assert_eq!(documents(&engine), HANDBOOK.len());
    let error = search_error(&engine, false, true).await;
    assert_names_the_repair(&error, &index, "has no keyword entries");
    let error = search_error(&engine, true, true).await;
    assert_names_the_repair(&error, &index, "has no keyword entries");
    assert!(says(
        &search(&engine, "warranty", true, false).await,
        "two years"
    ));

    ingest(&engine, handbook()).await;
    assert!(says(
        &search(&engine, "warranty", false, true).await,
        "two years"
    ));
}

#[tokio::test]
async fn a_damaged_keyword_index_names_the_repair_and_is_rebuilt_after_removal() {
    let dir = tempfile::tempdir().unwrap();
    let index = indexed_then_closed(dir.path()).await;
    std::fs::write(index.join("keyword").join("meta.json"), b"damaged").unwrap();

    {
        let engine = open(dir.path());
        let error = search_error(&engine, true, true).await;
        assert_names_the_repair(&error, &index, "is damaged");
        assert_eq!(documents(&engine), HANDBOOK.len());
    }
    std::fs::remove_dir_all(&index).unwrap();

    let engine = open(dir.path());
    ingest(&engine, handbook()).await;
    assert!(says(
        &search(&engine, "warranty", false, true).await,
        "two years"
    ));
}

async fn search_error(engine: &Arc<Engine>, dense: bool, keyword: bool) -> String {
    let request: RetrieveRequest = serde_json::from_value(json!({
        "collection": "docs",
        "query": "warranty",
        "dense": dense,
        "keyword": keyword,
    }))
    .unwrap();
    engine.retrieve(&request).await.unwrap_err().to_string()
}

fn assert_names_the_repair(error: &str, index: &Path, problem: &str) {
    for words in [
        "the search index of collection 'docs'",
        problem,
        &format!("delete the folder {}", index.display()),
        "index the collection's sources again",
    ] {
        assert!(error.contains(words), "{words}: {error}");
    }
}

async fn remove_the_index_and_index_again(dir: &Path, index: &Path) {
    std::fs::remove_dir_all(index).unwrap();

    let engine = open(dir);
    let report = ingest(&engine, handbook()).await;
    assert_eq!(report.embedded, 0);
    assert_eq!(report.embeddings_cached, HANDBOOK.len());
    assert_eq!(
        search(&engine, "warranty", true, false).await.len(),
        HANDBOOK.len()
    );
}

#[tokio::test]
async fn a_removed_vector_file_is_named_and_is_rebuilt_with_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let index = indexed_then_closed(dir.path()).await;
    std::fs::remove_file(index.join("vectors").join("vectors.f32")).unwrap();

    {
        let engine = open(dir.path());
        assert_eq!(documents(&engine), HANDBOOK.len());
        let error = search_error(&engine, true, false).await;
        assert_names_the_repair(&error, &index, "has lost 3 vector entries");
        assert!(says(
            &search(&engine, "warranty", false, true).await,
            "two years"
        ));
    }
    remove_the_index_and_index_again(dir.path(), &index).await;
}

#[tokio::test]
async fn a_truncated_vector_file_is_named_and_is_rebuilt_with_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let index = indexed_then_closed(dir.path()).await;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(index.join("vectors").join("vectors.f32"))
        .unwrap();
    let length = file.metadata().unwrap().len();
    file.set_len(length / 2).unwrap();
    drop(file);

    {
        let engine = open(dir.path());
        assert_eq!(documents(&engine), HANDBOOK.len());
        let error = search_error(&engine, true, false).await;
        assert_names_the_repair(&error, &index, "has lost 2 vector entries");
        assert!(says(
            &search(&engine, "warranty", false, true).await,
            "two years"
        ));
        ingest(
            &engine,
            vec![source("returns.md", "# Returns\n\nReturns need a receipt.")],
        )
        .await;
        assert_eq!(
            search(&engine, "warranty", true, false).await.len(),
            HANDBOOK.len() + 1
        );
    }
    remove_the_index_and_index_again(dir.path(), &index).await;
}

fn change_bytes_of_one_entry(index: &Path) {
    let path = index.join("vectors").join("vectors.f32");
    let written = std::fs::metadata(&path).unwrap().modified().unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[16..24].iter_mut().for_each(|byte| *byte ^= 0x5a);
    std::fs::write(&path, bytes).unwrap();
    let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    file.set_modified(written + Duration::from_secs(1)).unwrap();
}

fn cut_the_vector_file_in_half(index: &Path) {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(index.join("vectors").join("vectors.f32"))
        .unwrap();
    let length = file.metadata().unwrap().len();
    file.set_len(length / 2).unwrap();
}

async fn index_again_in_the_running_engine(engine: &Arc<Engine>) {
    let report = ingest(engine, handbook()).await;
    assert_eq!(report.embedded, 0);
    assert_eq!(
        search(engine, "warranty", true, false).await.len(),
        HANDBOOK.len()
    );
}

#[tokio::test]
async fn changed_bytes_in_the_vector_file_are_named_and_repaired_by_indexing_again() {
    let dir = tempfile::tempdir().unwrap();
    let index = indexed_then_closed(dir.path()).await;
    change_bytes_of_one_entry(&index);

    let engine = open(dir.path());
    let error = search_error(&engine, true, false).await;
    assert_names_the_repair(&error, &index, "has lost 1 vector entries");
    index_again_in_the_running_engine(&engine).await;
    drop(engine);
    assert_eq!(
        search(&open(dir.path()), "warranty", true, false)
            .await
            .len(),
        HANDBOOK.len()
    );
}

#[tokio::test]
async fn bytes_changed_while_lumen_runs_are_named_and_repaired_by_indexing_again() {
    let dir = tempfile::tempdir().unwrap();
    let index = indexed_then_closed(dir.path()).await;
    let engine = open(dir.path());
    search(&engine, "warranty", true, false).await;
    change_bytes_of_one_entry(&index);

    let error = search_error(&engine, true, false).await;
    assert_names_the_repair(&error, &index, "has lost 1 vector entries");
    index_again_in_the_running_engine(&engine).await;
}

#[tokio::test]
async fn a_vector_file_cut_short_while_lumen_runs_is_named_and_repaired_by_indexing_again() {
    let dir = tempfile::tempdir().unwrap();
    let index = indexed_then_closed(dir.path()).await;
    let engine = open(dir.path());
    search(&engine, "warranty", true, false).await;
    cut_the_vector_file_in_half(&index);

    let error = search_error(&engine, true, false).await;
    assert_names_the_repair(&error, &index, "has lost 2 vector entries");
    index_again_in_the_running_engine(&engine).await;
}

#[tokio::test]
async fn a_lost_entry_of_a_source_that_is_gone_is_repaired_in_the_running_engine() {
    let dir = tempfile::tempdir().unwrap();
    let index = indexed_then_closed(dir.path()).await;
    let engine = open(dir.path());
    change_bytes_of_one_entry(&index);
    search_error(&engine, true, false).await;

    ingest(&engine, handbook().split_off(1)).await;

    assert_eq!(
        search(&engine, "warranty", true, false).await.len(),
        HANDBOOK.len()
    );
}

#[tokio::test]
async fn a_removed_vector_folder_is_named_and_is_refilled_by_indexing_again() {
    let dir = tempfile::tempdir().unwrap();
    let index = indexed_then_closed(dir.path()).await;
    std::fs::remove_dir_all(index.join("vectors")).unwrap();

    let engine = open(dir.path());
    let error = search_error(&engine, true, false).await;
    assert_names_the_repair(&error, &index, "has no vector entries");

    let report = ingest(&engine, handbook()).await;
    assert_eq!(report.unchanged, HANDBOOK.len());
    assert_eq!(report.embedded, 0);
    assert_eq!(report.embeddings_cached, HANDBOOK.len());
    assert_eq!(
        search(&engine, "warranty", true, false).await.len(),
        HANDBOOK.len()
    );
    assert_eq!(ingest(&engine, handbook()).await.chunks, 0);
}

#[tokio::test]
async fn an_index_without_a_row_record_still_searches_and_names_a_missing_vector_file() {
    let dir = tempfile::tempdir().unwrap();
    let index = indexed_then_closed(dir.path()).await;
    std::fs::remove_file(index.join("vectors").join("vectors.rows")).unwrap();
    assert_eq!(
        search(&open(dir.path()), "warranty", true, false)
            .await
            .len(),
        HANDBOOK.len()
    );

    std::fs::remove_file(index.join("vectors").join("vectors.f32")).unwrap();
    let error = search_error(&open(dir.path()), true, false).await;
    assert_names_the_repair(&error, &index, "has lost 3 vector entries");

    std::fs::remove_file(index.join("vectors").join("vectors.sums")).unwrap();
    let error = search_error(&open(dir.path()), true, false).await;
    assert_names_the_repair(&error, &index, "has no vector entries");
}

#[tokio::test]
async fn a_failed_indexing_does_not_stop_search_after_another_source_is_indexed() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path());
    ingest(&engine, handbook()).await;

    database(dir.path())
        .execute_batch(
            "CREATE TRIGGER full BEFORE INSERT ON embedding_cache
             BEGIN SELECT RAISE(FAIL, 'disk full'); END",
        )
        .unwrap();
    let pipeline = engine.pipeline(None).unwrap();
    let error = engine
        .ingest(
            &collection(&engine),
            revised_handbook().into(),
            &pipeline,
            |_, _| {},
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("disk full"), "{error}");
    database(dir.path())
        .execute_batch("DROP TRIGGER full")
        .unwrap();

    ingest(
        &engine,
        vec![source("returns.md", "# Returns\n\nReturns need a receipt.")],
    )
    .await;
    assert!(says(
        &search(&engine, "returns receipt", true, false).await,
        "need a receipt"
    ));
}

fn damage_model(dir: &Path, id: &str) -> PathBuf {
    let folder = dir.join("models").join(id);
    std::fs::create_dir_all(&folder).unwrap();
    for file in ["model.onnx", "tokenizer.json", "config.json"] {
        std::fs::write(folder.join(file), b"damaged").unwrap();
    }
    folder
}

async fn verify(engine: &Arc<Engine>, assurance: Option<&str>) -> (StatusCode, Value) {
    let mut body = json!({
        "format": lumen_verify::FORMAT,
        "answer": "Refunds are accepted within ninety days.",
        "passages": ["Refunds are accepted within thirty days of purchase."]
    });
    if let Some(assurance) = assurance {
        body["options"] = json!({ "assurance": assurance });
    }
    let request = Request::post("/v1/verify")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn unavailable(status: StatusCode, problem: &Value) -> String {
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{problem}");
    assert_eq!(problem["type"], "/problems/verify/model-unavailable");
    assert!(problem.get("sentences").is_none(), "{problem}");
    problem["detail"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_damaged_checker_model_gives_no_verdict_and_removing_it_names_the_pull() {
    let dir = tempfile::tempdir().unwrap();
    let folder = damage_model(dir.path(), CHECKER);
    let checker = |c: &mut ServerConfig| c.pipeline.verify.model = CHECKER.into();

    let engine = open_with(dir.path(), checker);
    let (status, problem) = verify(&engine, None).await;
    let detail = unavailable(status, &problem);
    assert!(detail.contains(CHECKER), "{detail}");
    assert!(!detail.contains("not downloaded"), "{detail}");
    assert!(
        detail.contains(&format!("run `lumen pull {CHECKER}`, which checks")),
        "{detail}"
    );

    let (status, report) = verify(&engine, Some("exact")).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_ne!(report["status"], "supported", "{report}");

    std::fs::remove_file(folder.join("model.onnx")).unwrap();
    let engine = open_with(dir.path(), checker);
    let (status, problem) = verify(&engine, None).await;
    let detail = unavailable(status, &problem);
    assert!(detail.contains("not downloaded"), "{detail}");
    assert!(
        detail.contains(&format!("lumen pull {CHECKER}")),
        "{detail}"
    );
}

#[tokio::test]
async fn a_damaged_embedding_model_stops_indexing_and_keeps_what_was_indexed() {
    let dir = tempfile::tempdir().unwrap();
    damage_model(dir.path(), EMBEDDER);
    let engine = open(dir.path());
    ingest(&engine, handbook()).await;

    let mut pipeline = engine.pipeline(None).unwrap();
    pipeline.embedder = EMBEDDER.into();
    let error = engine
        .ingest(
            &collection(&engine),
            revised_handbook().into(),
            &pipeline,
            |_, _| {},
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("model"), "{error}");
    assert!(
        error.contains(&format!("run `lumen pull {EMBEDDER}`, which checks")),
        "{error}"
    );

    assert_eq!(documents(&engine), HANDBOOK.len());
    assert!(says(
        &search(&engine, "refunds accepted", true, true).await,
        "thirty days"
    ));
}

#[tokio::test]
async fn a_clock_that_jumped_back_loses_nothing_and_indexing_still_runs() {
    let dir = tempfile::tempdir().unwrap();
    {
        let engine = open(dir.path());
        ingest(&engine, handbook()).await;
        engine
            .store
            .create_job("ingest", Some(&collection(&engine).id), Some(JOB_KEY))
            .unwrap();
    }
    shift_leases(dir.path(), 30 * DAY_MS);
    database(dir.path())
        .execute(
            "UPDATE documents SET updated_at = updated_at + ?1",
            [30 * DAY_MS],
        )
        .unwrap();

    let engine = open(dir.path());
    assert_eq!(documents(&engine), HANDBOOK.len());
    assert!(says(
        &search(&engine, "refunds accepted", true, true).await,
        "thirty days"
    ));
    let pipeline = engine.pipeline(None).unwrap();
    let (job, _) = engine
        .start_ingest(collection(&engine), pipeline, None, |_| async {
            Ok(Loaded::from(revised_handbook()))
        })
        .unwrap();
    let done = finished(&engine, &job.id).await;
    assert_eq!(done.status, "succeeded", "{:?}", done.message);
    let hits = search(&engine, "refunds accepted", true, true).await;
    assert!(says(&hits, "ten days"), "{hits:?}");
    assert!(!says(&hits, "thirty days"), "{hits:?}");
}

#[tokio::test]
async fn a_clock_far_ahead_frees_abandoned_work_and_keeps_every_document() {
    let dir = tempfile::tempdir().unwrap();
    let job = {
        let engine = open(dir.path());
        ingest(&engine, handbook()).await;
        let docs = collection(&engine);
        let index = engine.default_index(&docs).unwrap();
        engine
            .store
            .set_index_status(&index, IndexStatus::Building)
            .unwrap();
        engine
            .store
            .create_job("ingest", Some(&docs.id), Some(JOB_KEY))
            .unwrap()
            .0
    };
    shift_leases(dir.path(), -3650 * DAY_MS);
    database(dir.path())
        .execute(
            "UPDATE documents SET updated_at = updated_at - ?1",
            [3650 * DAY_MS],
        )
        .unwrap();

    let engine = open(dir.path());
    assert_eq!(documents(&engine), HANDBOOK.len());
    let abandoned = engine.store.job(&job.id).unwrap().unwrap();
    assert_eq!(abandoned.status, "interrupted");
    let message = abandoned.message.unwrap_or_default();
    assert!(message.contains("run the ingest again"), "{message}");
    let indexes = engine.store.indexes(&collection(&engine).id).unwrap();
    assert_eq!(indexes[0].status, IndexStatus::Interrupted);
    assert!(says(
        &search(&engine, "refunds accepted", true, true).await,
        "thirty days"
    ));

    let pipeline = engine.pipeline(None).unwrap();
    let (again, started) = engine
        .start_ingest(collection(&engine), pipeline, Some(JOB_KEY), |_| async {
            Ok(Loaded::from(handbook()))
        })
        .unwrap();
    assert!(started);
    let done = finished(&engine, &again.id).await;
    assert_eq!(done.status, "succeeded", "{:?}", done.message);
}
