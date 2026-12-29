use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lumen_core::config::PipelineConfig;
use lumen_core::types::LlmPolicy;
use lumen_ingest::load::load_dir;
use lumen_server::{Engine, ServerConfig, backup};
use lumen_store::{KeywordIndex, LOCAL_WORKSPACE, MessageRole, NewMessage, Part};

const PLAIN: &str = "the disk is full: free some space";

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

struct Filler(PathBuf);

impl Filler {
    fn fill(disk: &Path) -> Self {
        let path = disk.join("filler");
        let mut file = std::fs::File::create(&path).unwrap();
        for size in [1 << 20, 1 << 12, 1] {
            let block = vec![0u8; size];
            while file.write_all(&block).is_ok() {}
        }
        Self(path)
    }

    fn free(self) {
        std::fs::remove_file(self.0).unwrap();
    }
}

fn said(words: &str) -> NewMessage {
    NewMessage {
        role: MessageRole::User,
        parts: vec![Part::text(words)],
        ..NewMessage::default()
    }
}

fn notes(file: &str, lines: usize) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let text: String = (0..lines)
        .map(|n| format!("Shelf {n} of the {file} shed holds {n} jars.\n\n"))
        .collect();
    std::fs::write(folder.path().join(format!("{file}.md")), text).unwrap();
    folder
}

#[tokio::test]
async fn a_full_disk_is_said_plainly_loses_nothing_and_work_goes_on_after_space_is_freed() {
    let Some(disk) = std::env::var_os("LUMEN_SMALL_DISK").map(PathBuf::from) else {
        eprintln!("skipped: LUMEN_SMALL_DISK names no small disk to fill; CI sets one on Linux");
        return;
    };
    let root = tempfile::tempdir_in(&disk).unwrap();
    let engine = engine(&root.path().join("data"));
    let store = &engine.store;
    let collection = store.create_collection("disk", LlmPolicy::NoLlm).unwrap();
    let pipeline = engine.pipeline(None).unwrap();
    let first = notes("first", 3);
    engine
        .ingest(
            &collection,
            load_dir(first.path(), "").unwrap(),
            &pipeline,
            |_, _| {},
        )
        .await
        .unwrap();
    let conversation = store
        .create_conversation(LOCAL_WORKSPACE, "default", "shed", "owner")
        .unwrap()
        .id;
    store
        .add_message(LOCAL_WORKSPACE, &conversation, &said("before"), "owner")
        .unwrap();
    let exports = root.path().join("exports");
    let earlier = backup::export(store, &engine.config.data_dir, &exports, 1_000).unwrap();

    let second = notes("second", 20_000);
    let long = "a long answer ".repeat(200_000);
    let filler = Filler::fill(&disk);

    let new_index = KeywordIndex::open(&root.path().join("new-index"))
        .map(drop)
        .unwrap_err()
        .to_string();
    assert!(new_index.contains(PLAIN), "new index: {new_index}");
    let kept = engine.config.data_dir.join("indexes");
    for index in std::fs::read_dir(kept).unwrap() {
        if let Err(error) = KeywordIndex::open(&index.unwrap().path().join("keyword")) {
            assert!(error.to_string().contains(PLAIN), "kept index: {error}");
        }
    }
    let indexing = engine
        .ingest(
            &collection,
            load_dir(second.path(), "").unwrap(),
            &pipeline,
            |_, _| {},
        )
        .await
        .map(drop)
        .unwrap_err()
        .to_string();
    assert!(indexing.contains(PLAIN), "indexing: {indexing}");
    let answer = store
        .add_message(LOCAL_WORKSPACE, &conversation, &said(&long), "owner")
        .map(drop)
        .unwrap_err()
        .to_string();
    assert!(answer.contains(PLAIN), "answer: {answer}");
    let copy = backup::export(store, &engine.config.data_dir, &exports, 90_000_000)
        .map(drop)
        .unwrap_err()
        .to_string();
    assert!(copy.contains(PLAIN), "backup: {copy}");

    assert!(earlier.is_dir());
    assert_eq!(store.documents(&collection.id).unwrap()[0].uri, "first.md");
    assert_eq!(
        store
            .messages(LOCAL_WORKSPACE, &conversation)
            .unwrap()
            .len(),
        1
    );

    filler.free();

    engine
        .ingest(
            &collection,
            load_dir(second.path(), "").unwrap(),
            &pipeline,
            |_, _| {},
        )
        .await
        .unwrap();
    store
        .add_message(LOCAL_WORKSPACE, &conversation, &said(&long), "owner")
        .unwrap();
    backup::export(store, &engine.config.data_dir, &exports, 180_000_000).unwrap();
}
