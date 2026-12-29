use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use lumen_core::config::PipelineConfig;
use lumen_core::content_hash;
use lumen_core::types::{ChunkDraft, Collection, DocKind, LlmPolicy, SourceDoc};
use lumen_ingest::folder;
use lumen_ingest::load::load_dir;
use lumen_llm::{ProviderConfig, ProviderKind};
use lumen_server::mock::MockOptions;
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    DEFAULT_PROJECT, LOCAL_WORKSPACE, NewSource, Role, SeenFile, SourceItem, SourceListing,
    SourceStatus,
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

fn data_dir() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

fn location(folder: &Path) -> String {
    let folder = folder.canonicalize().unwrap().display().to_string();
    folder.trim_start_matches(r"\\?\").into()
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
        openai_effort: Default::default(),
        openai_address: None,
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
    let data = data_dir();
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
        location: location(&folder),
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

const NOTE: &str = "The harbour crane is painted green every spring.";
const CRANE: &str = "What colour is the harbour crane?";
const SCAN: &[u8] = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /Contents 4 0 R /Resources << >> >>\nendobj\n4 0 obj\n<< /Length 10 >>\nstream\n0 0 9 9 re\nendstream\nendobj\nxref\n0 5\n0000000000 65535 f \n0000000009 00000 n \n0000000058 00000 n \n0000000115 00000 n \n0000000215 00000 n \ntrailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n275\n%%EOF\n";
const LOCKED: &[u8] = b"\xD0\xCF\x11\xE0..E\0n\0c\0r\0y\0p\0t\0e\0d\0P\0a\0c\0k\0a\0g\0e\0";

struct Shelf {
    data: tempfile::TempDir,
    engine: Arc<Engine>,
}

impl Shelf {
    async fn new() -> Self {
        let data = data_dir();
        let engine = engine(&data.path().join("data")).await;
        engine
            .store
            .create_collection("docs", LlmPolicy::LocalOnly)
            .unwrap();
        Self { data, engine }
    }

    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let file = self.data.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, bytes).unwrap();
        file
    }

    fn body(&self, folder: &str) -> Value {
        json!({ "collection": "docs", "location": self.data.path().join(folder) })
    }

    async fn send(
        &self,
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
        let body = match body {
            Value::Null => Body::empty(),
            body => Body::from(body.to_string()),
        };
        let response = lumen_server::api::router(self.engine.clone())
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 64 << 20)
            .await
            .unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn get(&self, uri: &str) -> Value {
        let (status, body) = self.send(None, "GET", uri, Value::Null).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn add(&self, folder: &str) -> String {
        let (status, body) = self
            .send(None, "POST", "/v1/sources", self.body(folder))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert_eq!(body["state"], "reading");
        body["id"].as_str().unwrap().to_string()
    }

    async fn until(&self, id: &str, reached: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..12_000 {
            let folder = self.get(&format!("/v1/sources/{id}")).await;
            if reached(&folder) {
                return folder;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        panic!("source {id} did not get there within a minute");
    }

    async fn read(&self, folder: &str) -> (String, Value) {
        let id = self.add(folder).await;
        let folder = self.until(&id, |f| f["state"] != "reading").await;
        (id, folder)
    }

    async fn sync(&self, id: &str) -> Value {
        let uri = format!("/v1/sources/{id}/sync");
        let (status, body) = self.send(None, "POST", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        self.until(id, |f| f["state"] != "reading").await
    }

    async fn files(&self, id: &str, state: &str) -> Vec<(String, String)> {
        let files = self
            .get(&format!("/v1/sources/{id}/files?state={state}"))
            .await;
        let text = |file: &Value, field: &str| file[field].as_str().unwrap().to_string();
        files
            .as_array()
            .unwrap()
            .iter()
            .map(|f| (text(f, "path"), text(f, "reason")))
            .collect()
    }

    async fn found(&self, question: &str) -> Vec<String> {
        let body = json!({ "collection": "docs", "query": question });
        let (status, body) = self.send(None, "POST", "/v1/retrieve", body).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let hits = body["hits"].as_array().unwrap();
        hits.iter()
            .map(|h| h["document_uri"].as_str().unwrap().to_string())
            .collect()
    }

    fn sql(&self, statements: &str) {
        let database = rusqlite::Connection::open(self.engine.config.db_path()).unwrap();
        database.execute_batch(statements).unwrap();
    }

    async fn removals_finished(&self) {
        for _ in 0..12_000 {
            if self.engine.store.unfinished_removals().unwrap().is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("the removal did not finish within a minute");
    }

    async fn start_until_removals_finished(&self) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let stopped = async {
            let _ = stopped.await;
        };
        let serve = lumen_server::api::serve(self.engine.clone(), listener, stopped);
        let server = tokio::spawn(serve);
        self.removals_finished().await;
        stop.send(()).unwrap();
        server.await.unwrap().unwrap();
    }

    async fn entries(&self) -> u64 {
        let collection = self.engine.store.collection("docs").unwrap().unwrap();
        let index = &self.engine.store.indexes(&collection.id).unwrap()[0];
        self.engine.index(&index.id).await.unwrap().keyword.len()
    }

    fn uris(&self) -> Vec<String> {
        let collection = self.engine.store.collection("docs").unwrap().unwrap();
        let documents = self.engine.store.documents(&collection.id).unwrap();
        documents.into_iter().map(|d| d.uri).collect()
    }

    fn key(&self, name: &str, groups: &[&str], role: Role) -> String {
        let secret = lumen_server::api::guard::generate_key();
        let hash = lumen_server::api::guard::hash_key(&secret);
        let groups: Vec<String> = groups.iter().map(|g| (*g).into()).collect();
        self.engine
            .store
            .insert_api_key(name, name, &hash, &groups, Some(role))
            .unwrap();
        secret
    }
}

fn reasons(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(a, b)| ((*a).into(), (*b).into()))
        .collect()
}

#[tokio::test]
async fn every_file_that_could_not_be_read_has_its_reason() {
    let shelf = Shelf::new().await;
    shelf.write("notes/crane.md", NOTE);
    shelf.write("notes/scan.pdf", SCAN);
    shelf.write("notes/locked.docx", LOCKED);
    shelf.write("notes/photo.heic", "x");
    shelf.write("notes/empty.txt", "");
    shelf.write("notes/large.txt", vec![b'a'; 1024 * 1024 + 1]);
    let (id, folder) = shelf.read("notes").await;
    assert_eq!(folder["state"], "ready");
    assert_eq!(folder["name"], "notes");
    assert!(folder["last_sync_at"].is_i64());
    assert_eq!(
        folder["counts"],
        json!({ "ok": 1, "partial": 0, "skipped": 3, "failed": 2 })
    );
    assert_eq!(
        shelf.files(&id, "failed").await,
        reasons(&[
            ("locked.docx", folder::LOCKED),
            ("scan.pdf", folder::SCANNED)
        ])
    );
    assert_eq!(
        shelf.files(&id, "skipped").await,
        reasons(&[
            ("empty.txt", folder::EMPTY),
            (
                "large.txt",
                "It is larger than 1 MB, the limit for this kind of file."
            ),
            ("photo.heic", folder::UNKNOWN_FORMAT),
        ])
    );
    assert_eq!(shelf.found(CRANE).await, ["notes/crane.md"]);

    shelf.write("notes/locked.docx", "still not a Word file");
    shelf.write("notes/empty.txt", "The lighthouse is white.");
    std::fs::remove_file(shelf.data.path().join("notes/scan.pdf")).unwrap();
    let folder = shelf.sync(&id).await;
    assert_eq!(
        folder["counts"],
        json!({ "ok": 2, "partial": 0, "skipped": 2, "failed": 1 })
    );
}

#[tokio::test]
async fn a_renamed_file_of_another_kind_is_read_again() {
    let shelf = Shelf::new().await;
    let page = shelf.write("notes/page.txt", "<h1>Crane</h1><p>The crane is green.</p>");
    let (id, _) = shelf.read("notes").await;
    std::fs::rename(&page, page.with_extension("html")).unwrap();
    shelf.sync(&id).await;
    let collection = shelf.engine.store.collection("docs").unwrap().unwrap();
    let documents = shelf.engine.store.documents(&collection.id).unwrap();
    assert_eq!(documents.len(), 1);
    let text = shelf.engine.store.document_text(&documents[0].id).unwrap();
    assert!(!text.unwrap().contains("<p>"));
}

#[tokio::test]
async fn a_folder_that_cannot_be_reached_keeps_its_files() {
    let shelf = Shelf::new().await;
    shelf.write("disk/notes/crane.md", NOTE);
    let (id, _) = shelf.read("disk/notes").await;
    let (folder, away) = (
        shelf.data.path().join("disk/notes"),
        shelf.data.path().join("away"),
    );
    std::fs::rename(&folder, &away).unwrap();
    let gone = shelf.sync(&id).await;
    std::fs::create_dir(&folder).unwrap();
    let not_mounted = shelf.sync(&id).await;
    shelf.write("disk/notes/stray.md", "Left below the drive.");
    shelf.engine.store.set_drive_of_source(&id, 1).unwrap();
    let another_drive = shelf.sync(&id).await;
    for view in [&gone, &not_mounted, &another_drive] {
        assert_eq!(view["state"], "not_reachable");
        assert_eq!(view["counts"]["ok"], 1);
        assert_eq!(view["reading"], Value::Null);
    }
    assert_eq!(shelf.found(CRANE).await, ["notes/crane.md"]);
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::rename(&away, &folder).unwrap();
    assert_eq!(shelf.sync(&id).await["state"], "ready");
}

#[tokio::test]
async fn the_first_files_answer_while_the_rest_is_read() {
    let shelf = Shelf::new().await;
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    for i in 0..1500 {
        let file = shelf.write(
            &format!("notes/{i}.md"),
            format!("Entry {i} of the parish register."),
        );
        let file = std::fs::File::options().write(true).open(file).unwrap();
        file.set_modified(old).unwrap();
    }
    shelf.write("notes/zz.md", NOTE);
    let id = shelf.add("notes").await;
    let early = shelf.until(&id, |f| f["counts"]["ok"] != 0).await;
    assert_eq!(early["state"], "reading");
    assert_eq!(early["counts"]["ok"], 100);
    assert_eq!(early["reading"]["total"], 1501);
    assert_eq!(shelf.found(CRANE).await[0], "notes/zz.md");
    let still = shelf.get(&format!("/v1/sources/{id}")).await;
    assert_eq!(still["state"], "reading");
    let done = shelf.until(&id, |f| f["state"] != "reading").await;
    assert_eq!(done["counts"]["ok"], 1501);
}

#[tokio::test]
async fn a_deleted_source_leaves_search_and_its_files_stay_on_disk() {
    let shelf = Shelf::new().await;
    let crane = shelf.write("notes/crane.md", NOTE);
    shelf.write("more/notes/light.md", "The lighthouse is white.");
    let (first, _) = shelf.read("notes").await;
    let (second, _) = shelf.read("more/notes").await;
    assert_eq!(shelf.uris(), ["notes (2)/light.md", "notes/crane.md"]);
    assert_eq!(shelf.entries().await, 2);
    assert!(shelf.found(CRANE).await.contains(&"notes/crane.md".into()));
    let uri = format!("/v1/sources/{first}");
    let (status, _) = shelf.send(None, "DELETE", &uri, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!shelf.found(CRANE).await.contains(&"notes/crane.md".into()));
    assert_eq!(shelf.uris(), ["notes (2)/light.md"]);
    assert_eq!(shelf.entries().await, 1);
    assert!(crane.exists());
    let left = shelf.get("/v1/sources?collection=docs").await;
    assert_eq!(left.as_array().unwrap().len(), 1);
    assert_eq!(left[0]["id"], second.as_str());
    let (status, _) = shelf.send(None, "GET", &uri, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(shelf.sync(&second).await["counts"]["ok"], 1);
    assert_eq!(shelf.uris(), ["notes (2)/light.md"]);
}

#[tokio::test]
async fn a_source_deleted_while_it_is_read_leaves_nothing_behind() {
    let shelf = Shelf::new().await;
    for i in 0..600 {
        shelf.write(
            &format!("notes/{i}.md"),
            format!("Entry {i} of the parish register."),
        );
    }
    let id = shelf.add("notes").await;
    shelf
        .until(&id, |f| f["reading"]["done"].as_u64() > Some(100))
        .await;
    let uri = format!("/v1/sources/{id}");
    let (status, _) = shelf.send(None, "DELETE", &uri, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for _ in 0..2000 {
        if shelf.uris().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert!(shelf.uris().is_empty());
}

#[tokio::test]
async fn a_source_deleted_while_a_batch_fails_leaves_nothing_behind() {
    let shelf = Shelf::new().await;
    for i in 0..9 {
        shelf.write(&format!("notes/{i}.md"), format!("Entry {i}."));
    }
    shelf.sql(
        "CREATE TRIGGER deleted AFTER INSERT ON documents WHEN NEW.uri LIKE '%/7.md' BEGIN
             INSERT INTO app_settings (key, value)
             SELECT 'removed_source:' || source_id,
                    json_object('collection', NEW.collection_id, 'uris', json_group_array(uri))
             FROM source_items GROUP BY source_id;
             DELETE FROM sources;
         END;
         CREATE TRIGGER failing BEFORE INSERT ON chunks
         WHEN NOT EXISTS (SELECT 1 FROM sources) BEGIN SELECT RAISE(ABORT, 'disk'); END;",
    );
    let store = &shelf.engine.store;
    let collection = store.collection("docs").unwrap().unwrap();
    let folder = shelf.data.path().join("notes").display().to_string();
    let source = shelf
        .engine
        .add_folder(&collection, &folder, LOCAL_WORKSPACE, DEFAULT_PROJECT, "me")
        .unwrap();
    for _ in 0..12_000 {
        let left = store.source(LOCAL_WORKSPACE, &source.id).unwrap();
        if left.is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    shelf.removals_finished().await;
    assert!(shelf.uris().is_empty());
    assert_eq!(shelf.entries().await, 0);
}

#[tokio::test]
async fn a_removal_that_was_cut_off_is_finished_at_the_next_start() {
    let shelf = Shelf::new().await;
    let crane = shelf.write("notes/crane.md", NOTE);
    shelf.write("notes/light.md", "The lighthouse is white.");
    let (id, _) = shelf.read("notes").await;
    let store = &shelf.engine.store;
    store.start_sync(LOCAL_WORKSPACE, &id).unwrap();
    store.delete_source(LOCAL_WORKSPACE, &id).unwrap();
    let doc = folder::read_file(crane.parent().unwrap(), &crane, "notes/crane.md".into())
        .unwrap()
        .doc;
    let collection = store.collection("docs").unwrap().unwrap();
    let pipeline = shelf.engine.pipeline(None).unwrap();
    shelf
        .engine
        .ingest(&collection, vec![doc].into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    assert_eq!(shelf.uris(), ["notes/crane.md"]);
    assert!(shelf.entries().await > 0);
    shelf.start_until_removals_finished().await;
    assert!(shelf.uris().is_empty());
    assert_eq!(shelf.entries().await, 0);
}

#[tokio::test]
async fn a_removal_that_cannot_be_finished_now_succeeds_and_is_finished_later() {
    let shelf = Shelf::new().await;
    shelf.write("notes/crane.md", NOTE);
    let (id, _) = shelf.read("notes").await;
    shelf.sql(
        "CREATE TRIGGER failing BEFORE UPDATE ON app_settings
         BEGIN SELECT RAISE(ABORT, 'disk'); END;",
    );
    let uri = format!("/v1/sources/{id}");
    let (status, _) = shelf.send(None, "DELETE", &uri, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(shelf.uris().is_empty());
    assert_eq!(shelf.entries().await, 1);
    shelf.sql("DROP TRIGGER failing;");
    shelf.start_until_removals_finished().await;
    assert_eq!(shelf.entries().await, 0);
}

#[tokio::test]
async fn a_folder_that_became_a_browser_profile_is_not_read_again() {
    let shelf = Shelf::new().await;
    shelf.write("notes/crane.md", NOTE);
    let (id, _) = shelf.read("notes").await;
    shelf.write("notes/light.md", "The lighthouse is white.");
    let profile = shelf.write("notes/Login Data", "x");
    assert_eq!(shelf.sync(&id).await["state"], "not_reachable");
    assert_eq!(shelf.uris(), ["notes/crane.md"]);
    std::fs::remove_file(profile).unwrap();
    assert_eq!(shelf.sync(&id).await["counts"]["ok"], 2);
}

#[tokio::test]
async fn only_an_admin_sees_the_text_of_an_error() {
    let shelf = Shelf::new().await;
    shelf.write("notes/crane.md", NOTE);
    shelf.sql(
        "CREATE TRIGGER failing BEFORE INSERT ON chunks
         BEGIN SELECT RAISE(ABORT, 'disk of the office'); END;",
    );
    let (id, folder) = shelf.read("notes").await;
    assert_eq!(folder["state"], "stopped");
    let uri = format!("/v1/sources/{id}");
    let mut problems = Vec::new();
    for role in [Role::Admin, Role::Editor] {
        let key = shelf.key(&format!("{role:?}"), &[], role);
        let (_, seen) = shelf.send(Some(&key), "GET", &uri, Value::Null).await;
        problems.push(seen["problem"].as_str().unwrap().to_string());
    }
    assert!(problems[0].contains("disk of the office"), "{problems:?}");
    assert_eq!(
        problems[1],
        "Lumen could not read on. An admin can see the reason."
    );
}

#[tokio::test]
async fn an_estimate_counts_the_files_and_adds_nothing() {
    let shelf = Shelf::new().await;
    for i in 0..9 {
        shelf.write(&format!("notes/{i}.md"), NOTE);
    }
    shelf.write("notes/.env", "TOKEN=1");
    shelf.write("notes/a.heic", "x");
    shelf.write("notes/b.heic", "x");
    shelf.write("notes/.drafts.md", NOTE);
    let ask = |folder: &str| {
        let body = shelf.body(folder);
        async { shelf.send(None, "POST", "/v1/sources/estimate", body).await }
    };
    let (status, estimate) = ask("notes").await;
    assert_eq!(status, StatusCode::OK, "{estimate}");
    assert_eq!(estimate["files"], 9);
    assert_eq!(estimate["bytes"], 9 * NOTE.len());
    assert!(estimate["seconds"].as_f64().unwrap() > 0.0);
    assert_eq!(
        estimate["left_out"],
        json!([
            { "reason": folder::UNKNOWN_FORMAT, "count": 2, "examples": ["a.heic", "b.heic"] },
            { "reason": folder::HIDDEN, "count": 1, "examples": [".drafts.md"] },
            { "reason": folder::SECRET, "count": 1, "examples": [".env"] },
        ])
    );
    let sources = shelf.get("/v1/sources?collection=docs").await;
    assert_eq!(sources, json!([]));
    assert!(shelf.uris().is_empty());

    shelf.read("notes").await;
    shelf.write("notes/inner/x.md", NOTE);
    for folder in ["notes", "notes/inner", ".", "nowhere", "/etc", "/"] {
        let (status, body) = ask(folder).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{folder}: {body}");
        let body = shelf.body(folder);
        let (status, _) = shelf.send(None, "POST", "/v1/sources", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{folder}");
    }
    let relative = json!({ "collection": "docs", "location": "notes" });
    let (status, _) = shelf.send(None, "POST", "/v1/sources", relative).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_sync_that_was_cut_off_is_shown_as_stopped() {
    let shelf = Shelf::new().await;
    shelf.write("notes/crane.md", NOTE);
    let (id, _) = shelf.read("notes").await;
    shelf.engine.store.start_sync(LOCAL_WORKSPACE, &id).unwrap();
    let view = shelf.get(&format!("/v1/sources/{id}")).await;
    assert_eq!(view["state"], "stopped");
    assert_eq!(shelf.sync(&id).await["state"], "ready");
}

#[tokio::test]
async fn reading_continues_by_itself_after_a_restart() {
    let shelf = Shelf::new().await;
    shelf.write("notes/crane.md", NOTE);
    let (id, _) = shelf.read("notes").await;
    shelf.write("notes/light.md", "The lighthouse is white.");
    shelf.engine.store.start_sync(LOCAL_WORKSPACE, &id).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(lumen_server::api::serve(
        shelf.engine.clone(),
        listener,
        async {
            let _ = stopped.await;
        },
    ));
    let folder = shelf.until(&id, |f| f["state"] == "ready").await;
    assert_eq!(folder["counts"]["ok"], 2);
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn one_file_can_be_tried_again_alone() {
    let shelf = Shelf::new().await;
    shelf.write("notes/crane.md", NOTE);
    shelf.write("notes/one.txt", "");
    shelf.write("notes/two.txt", "");
    let (id, before) = shelf.read("notes").await;
    assert_eq!(before["counts"]["skipped"], 2);
    shelf.write("notes/one.txt", "The lighthouse is white.");
    shelf.write("notes/two.txt", "The ferry is blue.");
    let again = async |path: &str| {
        let uri = format!("/v1/sources/{id}/sync?path={path}");
        let (status, body) = shelf.send(None, "POST", &uri, Value::Null).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{body}");
        shelf.until(&id, |f| f["state"] != "reading").await
    };
    let alone = again("one.txt").await;
    assert_eq!(alone["state"], "ready");
    assert_eq!(alone["counts"]["ok"], 2);
    assert_eq!(alone["counts"]["skipped"], 1);
    assert_eq!(alone["last_sync_at"], before["last_sync_at"]);
    assert!(
        shelf
            .found("What colour is the lighthouse?")
            .await
            .contains(&"notes/one.txt".into())
    );

    std::fs::remove_file(shelf.data.path().join("notes/one.txt")).unwrap();
    let whole = again("one.txt").await;
    assert_eq!(
        whole["counts"],
        json!({ "ok": 2, "partial": 0, "skipped": 0, "failed": 0 })
    );
    assert_eq!(shelf.uris(), ["notes/crane.md", "notes/two.txt"]);

    shelf.write("notes/three.txt", "The harbour is deep.");
    shelf.engine.store.start_sync(LOCAL_WORKSPACE, &id).unwrap();
    assert_eq!(again("two.txt").await["counts"]["ok"], 3);

    let folder = shelf.data.path().join("notes");
    std::fs::rename(&folder, shelf.data.path().join("away")).unwrap();
    let gone = again("two.txt").await;
    assert_eq!(gone["state"], "not_reachable");
    assert_eq!(gone["counts"]["ok"], 3);
}

#[tokio::test]
async fn a_source_deleted_after_its_import_was_cut_off_leaves_search() {
    let shelf = Shelf::new().await;
    let crane = shelf.write("notes/crane.md", NOTE);
    let collection = shelf.engine.store.collection("docs").unwrap().unwrap();
    let new = NewSource {
        project_id: DEFAULT_PROJECT.into(),
        collection_id: collection.id.clone(),
        location: location(crane.parent().unwrap()),
        ..NewSource::default()
    };
    let store = &shelf.engine.store;
    let source = store.create_source(LOCAL_WORKSPACE, &new, "owner").unwrap();
    let run = store.start_sync(LOCAL_WORKSPACE, &source.id).unwrap();
    let listing = SourceListing {
        files: vec![SeenFile {
            path: "crane.md".into(),
            uri: "notes/crane.md".into(),
            ..SeenFile::default()
        }],
        ..SourceListing::default()
    };
    store
        .apply_listing(LOCAL_WORKSPACE, &run, &listing)
        .unwrap();
    let doc = folder::read_file(crane.parent().unwrap(), &crane, "notes/crane.md".into())
        .unwrap()
        .doc;
    let pipeline = shelf.engine.pipeline(None).unwrap();
    shelf
        .engine
        .ingest(&collection, vec![doc].into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    assert_eq!(shelf.found(CRANE).await, ["notes/crane.md"]);
    let uri = format!("/v1/sources/{}", source.id);
    let (status, _) = shelf.send(None, "DELETE", &uri, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(shelf.found(CRANE).await.is_empty());
    assert_eq!(shelf.entries().await, 0);
}

const ROUTES: [(&str, &str); 5] = [
    ("GET", ""),
    ("GET", "/files?state=failed"),
    ("POST", "/sync"),
    ("DELETE", ""),
    ("GET", "/files?state=skipped"),
];

#[tokio::test]
async fn a_source_of_another_workspace_is_not_there() {
    let shelf = Shelf::new().await;
    shelf.write("notes/crane.md", NOTE);
    let (id, _) = shelf.read("notes").await;
    rusqlite::Connection::open(shelf.engine.config.db_path())
        .unwrap()
        .execute_batch(
            "INSERT INTO workspaces (id, name, created_by, created_at, updated_at) VALUES ('far', 'Far', 'owner', 1, 1);
             UPDATE sources SET workspace_id = 'far';",
        )
        .unwrap();
    for (method, rest) in ROUTES {
        let uri = format!("/v1/sources/{id}{rest}");
        let (status, body) = shelf.send(None, method, &uri, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}: {body}");
    }
    let listed = shelf.get("/v1/sources?collection=docs").await;
    assert_eq!(listed, json!([]));
    assert!(shelf.engine.store.source("far", &id).unwrap().is_some());
}

#[tokio::test]
async fn sources_follow_the_groups_and_roles_of_a_key() {
    let shelf = Shelf::new().await;
    shelf.write("notes/crane.md", NOTE);
    shelf.write("other/crane.md", NOTE);
    let (id, _) = shelf.read("notes").await;
    let store = &shelf.engine.store;
    let collection = store.collection("docs").unwrap().unwrap();
    store
        .set_read_groups(&collection.id, &["hr".into()])
        .unwrap();
    let outsider = shelf.key("outsider", &["eng"], Role::Admin);
    let editor = shelf.key("editor", &["hr"], Role::Editor);
    let admin = shelf.key("admin", &["hr"], Role::Admin);
    let list = "/v1/sources?collection=docs";
    let status = async |key: &str, method: &str, uri: &str, body: Value| {
        shelf.send(Some(key), method, uri, body).await.0
    };

    assert_eq!(
        status(&outsider, "GET", list, Value::Null).await,
        StatusCode::NOT_FOUND
    );
    for (method, rest) in ROUTES {
        let uri = format!("/v1/sources/{id}{rest}");
        assert_eq!(
            status(&outsider, method, &uri, Value::Null).await,
            StatusCode::NOT_FOUND
        );
        let wanted = match method {
            "GET" => StatusCode::OK,
            _ => StatusCode::FORBIDDEN,
        };
        assert_eq!(status(&editor, method, &uri, Value::Null).await, wanted);
    }
    for uri in ["/v1/sources", "/v1/sources/estimate"] {
        let body = || shelf.body("other");
        assert_eq!(
            status(&outsider, "POST", uri, body()).await,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            status(&editor, "POST", uri, body()).await,
            StatusCode::FORBIDDEN
        );
    }
    let (_, seen) = shelf.send(Some(&editor), "GET", list, Value::Null).await;
    assert_eq!(seen[0]["name"], "notes");
    assert_eq!(seen[0]["location"], Value::Null);
    let (_, seen) = shelf.send(Some(&admin), "GET", list, Value::Null).await;
    assert!(seen[0]["location"].as_str().unwrap().ends_with("notes"));
    let uri = format!("/v1/sources/{id}");
    assert_eq!(
        status(&admin, "DELETE", &uri, Value::Null).await,
        StatusCode::NO_CONTENT
    );
}
