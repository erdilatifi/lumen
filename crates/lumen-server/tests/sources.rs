use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_core::content_hash;
use lumen_core::types::{ChunkDraft, Collection, DocKind, LlmPolicy, SourceDoc};
use lumen_ingest::load::load_dir;
use lumen_llm::{ProviderConfig, ProviderKind};
use lumen_server::mock::MockOptions;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    DEFAULT_PROJECT, LOCAL_WORKSPACE, NewSource, SeenFile, SourceItem, SourceListing, SourceStatus,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const OWNERSHIP: &str = "# Ownership\n\nWhen the owner of a value goes out of scope, the value is dropped and its memory is freed.";
const LIFETIMES: &str = "# Lifetimes\n\nEvery reference in Rust has a lifetime, which is the scope for which that reference is valid.";
const QUESTION: &str = "What happens when the owner goes out of scope?";

struct Desk {
    data: tempfile::TempDir,
    folder: PathBuf,
    engine: Arc<Engine>,
    collection: Collection,
    source: String,
}

async fn mock_llm() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = lumen_server::mock::router(MockOptions::default());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}/v1")
}

async fn engine(dir: &Path) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    let provider = ProviderConfig {
        name: "mock".into(),
        base_url: mock_llm().await,
        model: "lumen-mock".into(),
        api_key_env: None,
        local: Some(true),
        max_concurrency: 4,
        timeout_secs: 10,
        kind: ProviderKind::Openai,
        api_version: None,
        named_only: false,
    };
    Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: vec![provider],
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 6000,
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
    .unwrap()
}

async fn desk() -> Desk {
    let data = tempfile::tempdir().unwrap();
    let folder = data.path().join("notes");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("ownership.md"), OWNERSHIP).unwrap();
    std::fs::write(folder.join("lifetimes.md"), LIFETIMES).unwrap();
    let engine = engine(&data.path().join("data")).await;
    let collection = engine
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap();
    let new = NewSource {
        project_id: DEFAULT_PROJECT.into(),
        collection_id: collection.id.clone(),
        location: folder.display().to_string(),
        ..NewSource::default()
    };
    let source = engine
        .store
        .create_source(LOCAL_WORKSPACE, &new, "owner")
        .unwrap()
        .id;
    let desk = Desk {
        data,
        folder,
        engine,
        collection,
        source,
    };
    desk.sync().await;
    desk
}

fn seen(doc: &SourceDoc) -> SeenFile {
    SeenFile {
        path: doc.uri.clone(),
        uri: doc.uri.clone(),
        content_hash: Some(content_hash(&doc.text)),
        ..SeenFile::default()
    }
}

impl Desk {
    async fn sync(&self) {
        let store = &self.engine.store;
        let run = store.start_sync(LOCAL_WORKSPACE, &self.source).unwrap();
        let Ok(loaded) = load_dir(&self.folder, "") else {
            store.source_not_reachable(LOCAL_WORKSPACE, &run).unwrap();
            return;
        };
        let docs: Vec<SourceDoc> = loaded.docs.map(|d| d.unwrap()).collect();
        let listing = SourceListing {
            files: docs.iter().map(seen).collect(),
            ..SourceListing::default()
        };
        let Ok(changes) = store.apply_listing(LOCAL_WORKSPACE, &run, &listing) else {
            store.source_not_reachable(LOCAL_WORKSPACE, &run).unwrap();
            return;
        };
        self.engine.forget_removed(&self.collection).await.unwrap();
        let read: Vec<SourceDoc> = docs
            .into_iter()
            .filter(|d| changes.to_read.contains(&d.uri))
            .collect();
        let items: Vec<SeenFile> = read.iter().map(seen).collect();
        let pipeline = self.engine.pipeline(None).unwrap();
        self.engine
            .ingest(&self.collection, read.into(), &pipeline, |_, _| {})
            .await
            .unwrap();
        for file in items {
            let item = SourceItem {
                document_id: self.document(&file.uri),
                path: file.path,
                content_hash: file.content_hash,
                ..SourceItem::default()
            };
            store.record_item(LOCAL_WORKSPACE, &run, &item).unwrap();
        }
        store.finish_sync(LOCAL_WORKSPACE, &run).unwrap();
    }

    fn document(&self, uri: &str) -> Option<String> {
        let documents = self.engine.store.documents(&self.collection.id).unwrap();
        documents.into_iter().find(|d| d.uri == uri).map(|d| d.id)
    }

    async fn ask(&self) -> Vec<Value> {
        let body = json!({ "collection": "docs", "query": QUESTION, "stream": true });
        let request = Request::post("/v1/query")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = lumen_server::api::router(self.engine.clone())
            .oneshot(request)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
            .await
            .unwrap();
        String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .filter_map(|d| serde_json::from_str(d.trim()).ok())
            .collect()
    }

    async fn answers_from(&self, uri: &str) -> bool {
        let events = self.ask().await;
        let done = events.last().unwrap();
        assert_eq!(done["type"], "done", "{events:?}");
        let answered = done["abstained"] == false;
        let named = events.iter().any(|e| e.to_string().contains(uri));
        assert_eq!(answered, named, "{events:?}");
        answered
    }

    fn list_without(&self, uri: &str) {
        let store = &self.engine.store;
        let run = store.start_sync(LOCAL_WORKSPACE, &self.source).unwrap();
        let docs = load_dir(&self.folder, "").unwrap().docs;
        let kept = SourceListing {
            files: docs
                .map(|d| seen(&d.unwrap()))
                .filter(|f| f.path != uri)
                .collect(),
            ..SourceListing::default()
        };
        store.apply_listing(LOCAL_WORKSPACE, &run, &kept).unwrap();
    }

    fn index_id(&self) -> String {
        let indexes = self.engine.store.indexes(&self.collection.id).unwrap();
        indexes[0].id.clone()
    }

    async fn entries(&self) -> (u64, usize) {
        let index = self.engine.index(&self.index_id()).await.unwrap();
        (index.keyword.len(), index.vector.len().await.unwrap())
    }

    fn status(&self) -> SourceStatus {
        let source = self.engine.store.source(LOCAL_WORKSPACE, &self.source);
        source.unwrap().unwrap().status
    }
}

#[tokio::test]
async fn no_answer_comes_from_a_deleted_file() {
    let desk = desk().await;
    assert!(desk.answers_from("ownership.md").await);
    assert_eq!(desk.entries().await, (2, 2));
    std::fs::remove_file(desk.folder.join("ownership.md")).unwrap();
    desk.sync().await;
    assert!(!desk.answers_from("ownership.md").await);
    assert_eq!(desk.entries().await, (1, 1));

    std::fs::write(desk.folder.join("ownership.md"), OWNERSHIP).unwrap();
    desk.sync().await;
    assert!(desk.answers_from("ownership.md").await);
    assert_eq!(desk.entries().await, (2, 2));
}

#[tokio::test]
async fn a_deleted_file_is_not_found_even_before_the_indexes_are_cleared() {
    let desk = desk().await;
    desk.list_without("ownership.md");
    assert_eq!(desk.entries().await, (2, 2));
    assert!(!desk.answers_from("ownership.md").await);
}

#[tokio::test]
async fn a_missing_folder_deletes_nothing() {
    let desk = desk().await;
    let away = desk.data.path().join("away");
    std::fs::rename(&desk.folder, &away).unwrap();
    desk.sync().await;
    assert_eq!(desk.status(), SourceStatus::NotReachable);
    assert_eq!(desk.entries().await, (2, 2));
    assert!(desk.answers_from("ownership.md").await);
    std::fs::rename(&away, &desk.folder).unwrap();
    desk.sync().await;
    assert_eq!(desk.status(), SourceStatus::Ready);
}

#[tokio::test]
async fn an_answer_names_a_renamed_file_by_its_new_name() {
    let desk = desk().await;
    let id = desk.document("ownership.md");
    let (from, to) = ("ownership.md", "renamed.md");
    std::fs::rename(desk.folder.join(from), desk.folder.join(to)).unwrap();
    desk.sync().await;
    assert_eq!(desk.document(to), id);
    assert!(desk.answers_from(to).await);
}

#[tokio::test]
async fn an_empty_folder_in_place_of_a_drive_deletes_nothing() {
    let desk = desk().await;
    std::fs::rename(&desk.folder, desk.data.path().join("away")).unwrap();
    std::fs::create_dir(&desk.folder).unwrap();
    desk.sync().await;
    assert_eq!(desk.status(), SourceStatus::NotReachable);
    assert_eq!(desk.entries().await, (2, 2));
    assert!(desk.answers_from("ownership.md").await);
}

#[tokio::test]
async fn no_answer_comes_from_a_file_deleted_after_its_import_was_cut_off() {
    let desk = desk().await;
    std::fs::rename(
        desk.folder.join("ownership.md"),
        desk.data.path().join("kept"),
    )
    .unwrap();
    desk.sync().await;
    std::fs::rename(desk.data.path().join("kept"), desk.folder.join("new.md")).unwrap();
    let store = &desk.engine.store;
    let run = store.start_sync(LOCAL_WORKSPACE, &desk.source).unwrap();
    let docs: Vec<SourceDoc> = load_dir(&desk.folder, "")
        .unwrap()
        .docs
        .map(|d| d.unwrap())
        .collect();
    let listing = SourceListing {
        files: docs.iter().map(seen).collect(),
        ..SourceListing::default()
    };
    store
        .apply_listing(LOCAL_WORKSPACE, &run, &listing)
        .unwrap();
    let pipeline = desk.engine.pipeline(None).unwrap();
    desk.engine
        .ingest(&desk.collection, docs.into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    assert!(desk.answers_from("new.md").await);
    std::fs::remove_file(desk.folder.join("new.md")).unwrap();
    desk.sync().await;
    assert!(!desk.answers_from("new.md").await);
    assert_eq!(desk.entries().await, (1, 1));
}

#[tokio::test]
async fn entries_of_a_deleted_file_are_cleared_after_a_stop_in_the_middle_of_an_import() {
    let desk = desk().await;
    let index = desk.engine.index(&desk.index_id()).await.unwrap();
    let store = &desk.engine.store;
    let changed = SourceDoc {
        uri: "ownership.md".into(),
        title: "ownership.md".into(),
        kind: DocKind::Markdown,
        language: None,
        text: "Changed text.".into(),
    };
    let (document, _) = store
        .upsert_document(&desk.collection.id, &changed)
        .unwrap();
    let draft = ChunkDraft {
        start: 0,
        end: 13,
        heading_path: vec![],
        text: changed.text.clone(),
    };
    let (old, new) = store
        .replace_chunks(&index.info.id, &document.id, &[draft])
        .unwrap();
    index.vector.delete(&old).await.unwrap();
    index
        .vector
        .upsert(&[(new[0].0, vec![1.0; index.info.dim])])
        .await
        .unwrap();
    std::fs::remove_file(desk.folder.join("ownership.md")).unwrap();
    desk.sync().await;
    assert_eq!(desk.entries().await, (1, 1));
}

#[tokio::test]
async fn vectors_of_a_deleted_file_are_cleared_when_its_words_are_already_gone() {
    let desk = desk().await;
    let index = desk.engine.index(&desk.index_id()).await.unwrap();
    let documents = desk.engine.store.documents(&desk.collection.id).unwrap();
    let document = documents.iter().find(|d| d.uri == "ownership.md").unwrap();
    index.keyword.replace_document(&document.id, &[]).unwrap();
    index.keyword.commit().unwrap();
    index.keyword.release();
    assert_eq!(desk.entries().await, (1, 2));
    std::fs::remove_file(desk.folder.join("ownership.md")).unwrap();
    desk.sync().await;
    assert_eq!(desk.entries().await, (1, 1));
}

#[tokio::test]
async fn clearing_waits_for_a_running_import_and_updates_the_open_index() {
    let desk = desk().await;
    let id = desk.index_id();
    let index_dir = desk.data.path().join("data/indexes").join(&id);
    let running = std::fs::File::open(index_dir.join("write.lock")).unwrap();
    running.lock().unwrap();
    desk.list_without("ownership.md");
    let clearing = {
        let (engine, collection) = (desk.engine.clone(), desk.collection.clone());
        tokio::spawn(async move { engine.forget_removed(&collection).await })
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!clearing.is_finished());
    assert_eq!(desk.entries().await, (2, 2));
    running.unlock().unwrap();
    clearing.await.unwrap().unwrap();
    assert_eq!(desk.entries().await, (1, 1));
    let index = desk.engine.index(&id).await.unwrap();
    assert_eq!(index.info.chunk_count, 1);
}
