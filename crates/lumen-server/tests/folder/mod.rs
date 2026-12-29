#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lumen_core::config::PipelineConfig;
use lumen_core::types::{Collection, LlmPolicy};
use lumen_server::background::{self, Machine, Running};
use lumen_server::retrieve::RetrieveRequest;
use lumen_server::watch::{DriveOf, Folders, KIND};
use lumen_server::{Engine, ServerConfig};
use lumen_store::{
    DEFAULT_PROJECT, ItemState, Job, LOCAL_WORKSPACE, NewSource, Source, SourceItem,
};
use serde_json::json;

pub struct PluggedIn;

impl Machine for PluggedIn {
    fn on_battery(&self) -> bool {
        false
    }

    fn free_mb(&self) -> Option<u64> {
        None
    }
}

pub fn new_dir() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}

fn location(folder: &Path) -> String {
    let folder = folder.canonicalize().unwrap().display().to_string();
    folder.trim_start_matches(r"\\?\").into()
}

#[cfg(unix)]
pub fn link(to: &Path, at: &Path) {
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[cfg(windows)]
pub fn link(to: &Path, at: &Path) {
    let mut make = std::process::Command::new("cmd");
    let made = make.args(["/C", "mklink", "/J"]).args([at, to]).output();
    assert!(made.unwrap().status.success());
}

fn open(dir: &Path) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    Engine::new(ServerConfig {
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
    })
    .unwrap()
}

#[derive(Debug, PartialEq)]
pub struct Content {
    pub documents: BTreeMap<String, (String, String, String, Vec<String>)>,
    pub entries: (u64, usize),
    pub items: BTreeMap<String, (ItemState, Option<String>, Option<String>)>,
}

pub struct Lumen {
    dir: PathBuf,
    settle: Duration,
    drive_of: DriveOf,
    pub engine: Arc<Engine>,
    pub collection: Collection,
    running: Option<Running>,
}

fn queue(engine: &Arc<Engine>, settle: Duration, drive_of: DriveOf) -> Option<Running> {
    Some(background::spawn(
        engine.clone(),
        vec![Arc::new(Folders { settle, drive_of })],
        Arc::new(PluggedIn),
    ))
}

const HOUR_MS: i64 = 3_600_000;

impl Lumen {
    pub fn on(runtime: &tokio::runtime::Runtime, dir: &Path) -> Self {
        let _inside = runtime.enter();
        Self::start(dir)
    }

    pub async fn kill(self, runtime: tokio::runtime::Runtime) {
        let (dir, engine) = (self.dir.clone(), Arc::downgrade(&self.engine));
        let ended = std::thread::spawn(move || runtime.shutdown_timeout(Duration::from_secs(10)));
        ended.join().unwrap();
        drop(self);
        let started = Instant::now();
        while engine.strong_count() > 0 {
            assert!(started.elapsed() < Duration::from_secs(20), "still alive");
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let database = rusqlite::Connection::open(dir.join("lumen.db")).unwrap();
        for table in ["jobs", "indexes"] {
            let earlier = format!("UPDATE {table} SET heartbeat_at = heartbeat_at - ?1");
            database.execute(&earlier, [HOUR_MS]).unwrap();
        }
    }

    pub fn start(dir: &Path) -> Self {
        Self::with_settle(dir, Duration::ZERO)
    }

    pub fn with_settle(dir: &Path, settle: Duration) -> Self {
        Self::with(dir, settle, Folders::default().drive_of)
    }

    pub fn with(dir: &Path, settle: Duration, drive_of: DriveOf) -> Self {
        let engine = open(dir);
        let collection = match engine.store.collection("docs").unwrap() {
            Some(collection) => collection,
            None => engine
                .store
                .create_collection("docs", LlmPolicy::LocalOnly)
                .unwrap(),
        };
        Self {
            dir: dir.to_path_buf(),
            settle,
            running: queue(&engine, settle, drive_of.clone()),
            drive_of,
            engine,
            collection,
        }
    }

    pub async fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop().await;
        }
    }

    pub async fn restart(mut self) -> Self {
        self.stop().await;
        let (dir, settle, drive_of) = (self.dir.clone(), self.settle, self.drive_of.clone());
        drop(self);
        Self::with(&dir, settle, drive_of)
    }

    pub fn connect(&self, folder: &Path) -> Source {
        let new = NewSource {
            project_id: DEFAULT_PROJECT.into(),
            collection_id: self.collection.id.clone(),
            location: location(folder),
            ..NewSource::default()
        };
        let store = &self.engine.store;
        store.create_source(LOCAL_WORKSPACE, &new, "owner").unwrap()
    }

    pub fn ask_to_compare(&self, source: &Source) -> String {
        let job = self.engine.queue_background(KIND, &source.id, None);
        job.unwrap().id
    }

    pub fn job(&self, id: &str) -> Job {
        self.engine.store.job(id).unwrap().unwrap()
    }

    pub async fn finished(&self, id: &str) {
        self.until("the compare ends", || self.job(id).status == "succeeded")
            .await;
    }

    pub async fn until(&self, what: &str, met: impl Fn() -> bool) {
        let started = Instant::now();
        while !met() {
            let failed = self.engine.store.jobs(5).unwrap();
            assert!(failed.iter().all(|j| j.status != "failed"), "{failed:?}");
            assert!(started.elapsed() < Duration::from_secs(60), "never: {what}");
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    pub async fn compare(&self, source: &Source) {
        self.finished(&self.ask_to_compare(source)).await;
    }

    pub fn source(&self, source: &Source) -> Source {
        let store = &self.engine.store;
        store.source(LOCAL_WORKSPACE, &source.id).unwrap().unwrap()
    }

    pub fn items(&self, source: &Source) -> Vec<SourceItem> {
        let store = &self.engine.store;
        store.source_items(LOCAL_WORKSPACE, &source.id).unwrap()
    }

    pub fn document(&self, uri: &str) -> Option<String> {
        let documents = self.engine.store.documents(&self.collection.id).unwrap();
        documents.into_iter().find(|d| d.uri == uri).map(|d| d.id)
    }

    pub async fn finds(&self, word: &str) -> bool {
        let request: RetrieveRequest =
            serde_json::from_value(json!({ "collection": "docs", "query": word })).unwrap();
        let found = self.engine.retrieve(&request).await.unwrap();
        found.hits.iter().any(|h| h.chunk.text.contains(word))
    }

    pub async fn content(&self, source: &Source) -> Content {
        let store = &self.engine.store;
        let index = store.indexes(&self.collection.id).unwrap().remove(0);
        let mut documents = BTreeMap::new();
        for d in store.documents(&self.collection.id).unwrap() {
            let text = store.document_text(&d.id).unwrap().unwrap();
            let chunks = store.chunks_for_document(&index.id, &d.id).unwrap();
            let chunks = chunks.into_iter().map(|c| c.text).collect();
            let kind = format!("{:?} {:?}", d.kind, d.language);
            documents.insert(d.uri, (d.title, kind, text, chunks));
        }
        let index = self.engine.index(&index.id).await.unwrap();
        let items = self.items(source).into_iter();
        Content {
            documents,
            entries: (index.keyword.len(), index.vector.len().await.unwrap()),
            items: items
                .filter(|i| i.state != ItemState::Removed)
                .map(|i| (i.path, (i.state, i.content_hash, i.reason)))
                .collect(),
        }
    }

    pub async fn equals_a_fresh_import(&self, source: &Source) {
        let dir = new_dir();
        let mut fresh = Lumen::start(dir.path());
        let same = fresh.connect(Path::new(&source.location));
        fresh.compare(&same).await;
        let (ours, theirs) = (self.content(source).await, fresh.content(&same).await);
        fresh.stop().await;
        for (uri, document) in &theirs.documents {
            assert_eq!(ours.documents.get(uri), Some(document), "{uri}");
        }
        for (path, item) in &theirs.items {
            assert_eq!(ours.items.get(path), Some(item), "{path}");
        }
        assert_eq!(ours.documents.len(), theirs.documents.len());
        assert_eq!(ours.items.len(), theirs.items.len());
        assert_eq!(ours.entries, theirs.entries);
    }
}
