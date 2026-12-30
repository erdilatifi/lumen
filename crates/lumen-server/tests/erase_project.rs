use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::Error;
use lumen_core::config::PipelineConfig;
use lumen_core::types::{Collection, LlmPolicy};
use lumen_ingest::load::load_dir;
use lumen_server::api::guard::{generate_key, hash_key};
use lumen_server::{Engine, ServerConfig};
use lumen_store::{LOCAL_WORKSPACE, NewProject, NewProjectCollection, Role};
use serde_json::{Value, json};
use tower::ServiceExt;

const MARKER: &str = "zanzibarquokka";

struct Kept {
    data: tempfile::TempDir,
    notes: tempfile::TempDir,
    engine: Arc<Engine>,
    project: String,
    collection: Collection,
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
        consolidation: Default::default(),
    })
    .unwrap()
}

async fn kept() -> Kept {
    let data = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let notes = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    std::fs::write(
        notes.path().join("notes.md"),
        format!("# Notes\n\nThe {MARKER} is kept in the shed."),
    )
    .unwrap();
    let engine = engine(data.path());
    let project = engine
        .store
        .create_project(
            LOCAL_WORKSPACE,
            &NewProject {
                name: MARKER.into(),
                llm_policy: LlmPolicy::NoLlm,
                ..NewProject::default()
            },
            "owner",
        )
        .unwrap()
        .id;
    let collection = engine
        .store
        .create_project_collection(
            LOCAL_WORKSPACE,
            &project,
            &NewProjectCollection {
                display_name: MARKER.into(),
                llm_policy: LlmPolicy::NoLlm,
                read_groups: Vec::new(),
            },
        )
        .unwrap()
        .collection;
    let pipeline = engine.pipeline(None).unwrap();
    let loaded = load_dir(notes.path(), "").unwrap();
    engine
        .ingest(&collection, loaded, &pipeline, |_, _| {})
        .await
        .unwrap();
    Kept {
        data,
        notes,
        engine,
        project,
        collection,
    }
}

fn admin_key(engine: &Engine) -> String {
    let key = generate_key();
    engine
        .store
        .insert_api_key(
            "eraser",
            &key[..12],
            &hash_key(&key),
            &["*".to_string()],
            Some(Role::Admin),
        )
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
    let request = request.body(Body::from(body.to_string())).unwrap();
    let response = lumen_server::api::router(engine.clone())
        .oneshot(request)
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

fn holding_marker(folder: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            holding_marker(&path, found);
            continue;
        }
        let bytes = std::fs::read(&path)
            .unwrap_or_default()
            .to_ascii_lowercase();
        if bytes
            .windows(MARKER.len())
            .any(|window| window == MARKER.as_bytes())
        {
            found.push(path.display().to_string());
        }
    }
}

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..600 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}");
}

impl Kept {
    fn index_folder(&self) -> std::path::PathBuf {
        let index = self.engine.store.indexes(&self.collection.id).unwrap();
        self.data.path().join("indexes").join(&index[0].id)
    }

    fn assert_gone(&self) {
        assert!(
            self.engine
                .store
                .collection(&self.collection.id)
                .unwrap()
                .is_none()
        );
        let mut found = Vec::new();
        holding_marker(self.data.path(), &mut found);
        assert_eq!(found, Vec::<String>::new());
        assert!(self.notes.path().join("notes.md").is_file());
    }
}

#[tokio::test]
async fn erasing_a_project_removes_its_text_and_stops_work_on_it() {
    let kept = kept().await;
    let index = kept.index_folder();
    assert!(index.exists());
    let clone = kept.data.path().join("scratch/git-notes-1");
    std::fs::create_dir_all(&clone).unwrap();
    std::fs::write(clone.join("a.md"), MARKER).unwrap();
    let copies = kept.data.path().join("worktrees");
    let (copy, other) = (copies.join(&kept.project), copies.join("another"));
    for folder in [&copy, &other] {
        std::fs::create_dir_all(folder.join("home")).unwrap();
    }
    std::fs::write(copy.join("home/a.md"), MARKER).unwrap();
    std::fs::write(kept.data.path().join("server.log"), "started").unwrap();

    let (release, held) = tokio::sync::oneshot::channel::<()>();
    let folder = kept.notes.path().to_path_buf();
    let pipeline = kept.engine.pipeline(None).unwrap();
    kept.engine
        .start_ingest(kept.collection.clone(), pipeline, None, |_| async move {
            held.await.unwrap();
            load_dir(&folder, "")
        })
        .unwrap();

    let uri = format!("/v1/projects/{}", kept.project);
    let (status, preview) = call(
        &kept.engine,
        None,
        "GET",
        &format!("{uri}/erase-preview"),
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    let body = json!({
        "name": MARKER,
        "seen": preview["seen"],
        "collections": [preview["collections"][0]["id"]],
    });
    let erase = format!("{uri}/erase");
    let (status, refused) = call(&kept.engine, None, "POST", &erase, body.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert!(index.exists());
    let key = admin_key(&kept.engine);
    let (status, erased) = call(&kept.engine, Some(&key), "POST", &erase, body).await;
    assert_eq!(status, StatusCode::OK, "{erased}");
    assert_eq!(erased["finished"], true);
    assert!(
        erased["kept"].to_string().contains("server.log"),
        "{erased}"
    );

    release.send(()).unwrap();
    until("the held ingest did not end", || {
        Arc::strong_count(&kept.engine) == 1
    })
    .await;

    assert!(!index.exists());
    assert!(!clone.exists());
    assert!(!copy.exists());
    assert!(other.exists());
    kept.assert_gone();
}

#[tokio::test]
async fn an_erase_stopped_after_any_step_is_finished_at_the_next_start() {
    for stopped_after in 0..4 {
        let kept = kept().await;
        let store = &kept.engine.store;
        let held = store
            .project_holdings(LOCAL_WORKSPACE, &kept.project)
            .unwrap();
        store
            .begin_project_erasure(
                LOCAL_WORKSPACE,
                &kept.project,
                &held.name,
                std::slice::from_ref(&kept.collection.id),
                &held.seen,
            )
            .unwrap();
        if stopped_after >= 1 {
            std::fs::remove_dir_all(kept.index_folder()).unwrap();
        }
        if stopped_after >= 2 {
            let erasure = store.unfinished_project_erasures().unwrap()[&kept.project].clone();
            store.erase_project_rows(&kept.project, &erasure).unwrap();
        }
        if stopped_after >= 3 {
            store.drop_deleted_words(LOCAL_WORKSPACE).unwrap();
        }

        kept.engine.continue_reading().unwrap();
        until("the erase was not finished", || {
            store.unfinished_project_erasures().unwrap().is_empty()
        })
        .await;

        kept.assert_gone();
    }
}

#[tokio::test]
async fn another_projects_running_clone_does_not_hold_up_the_erase() {
    let kept = kept().await;
    let scratch = kept.data.path().join("scratch");
    std::fs::create_dir_all(scratch.join("git-other-1")).unwrap();
    let running = std::fs::File::create(scratch.join("git-other-1.lock")).unwrap();
    running.try_lock().unwrap();
    let held = kept
        .engine
        .store
        .project_holdings(LOCAL_WORKSPACE, &kept.project)
        .unwrap();
    kept.engine
        .store
        .begin_project_erasure(LOCAL_WORKSPACE, &kept.project, &held.name, &[], &held.seen)
        .unwrap();

    let erased = kept.engine.finish_erasing(&kept.project).await.unwrap();

    assert!(erased.finished, "{:?}", erased.kept);
}

#[tokio::test]
async fn an_erase_goes_on_when_the_caller_stops_waiting() {
    let kept = kept().await;
    let store = &kept.engine.store;
    let held = store
        .project_holdings(LOCAL_WORKSPACE, &kept.project)
        .unwrap();
    store
        .begin_project_erasure(
            LOCAL_WORKSPACE,
            &kept.project,
            &held.name,
            std::slice::from_ref(&kept.collection.id),
            &held.seen,
        )
        .unwrap();

    let mut request = Box::pin(kept.engine.finish_erasing(&kept.project));
    tokio::select! {
        biased;
        _ = &mut request => {}
        () = std::future::ready(()) => {}
    }
    drop(request);

    until("the erase was not finished", || {
        store.unfinished_project_erasures().unwrap().is_empty()
    })
    .await;
    kept.assert_gone();
}

#[tokio::test]
async fn only_one_of_two_on_a_data_folder_erases() {
    let kept = kept().await;
    let store = &kept.engine.store;
    let held = store
        .project_holdings(LOCAL_WORKSPACE, &kept.project)
        .unwrap();
    store
        .begin_project_erasure(LOCAL_WORKSPACE, &kept.project, &held.name, &[], &held.seen)
        .unwrap();
    assert!(store.claim_project_erasure(&kept.project).unwrap());

    let other = engine(kept.data.path());
    let refused = other.finish_erasing(&kept.project).await;

    assert!(matches!(refused, Err(Error::Conflict(_))), "{refused:?}");
}

#[tokio::test]
async fn an_erase_waits_for_a_search_index_server_it_cannot_reach() {
    let kept = kept().await;
    let store = &kept.engine.store;
    store
        .find_or_create_index(&kept.collection.id, "", "", "qdrant", 256, &Value::Null)
        .unwrap();
    let held = store
        .project_holdings(LOCAL_WORKSPACE, &kept.project)
        .unwrap();
    store
        .begin_project_erasure(
            LOCAL_WORKSPACE,
            &kept.project,
            &held.name,
            std::slice::from_ref(&kept.collection.id),
            &held.seen,
        )
        .unwrap();

    let erased = kept.engine.finish_erasing(&kept.project).await.unwrap();

    assert!(!erased.finished);
    assert!(
        erased.kept[0].contains("search index server"),
        "{:?}",
        erased.kept
    );
    assert!(store.collection(&kept.collection.id).unwrap().is_some());
    assert_eq!(store.indexes(&kept.collection.id).unwrap().len(), 2);
    assert!(
        store
            .unfinished_project_erasures()
            .unwrap()
            .contains_key(&kept.project)
    );
}
