use std::path::Path;
use std::sync::Arc;

use lumen_core::abstain::Calibration;
use lumen_core::config::PipelineConfig;
use lumen_core::types::{Collection, DocKind, LlmPolicy, SourceDoc};
use lumen_server::retrieve::RetrieveRequest;
use lumen_server::{Engine, ServerConfig};

fn process(dir: &Path) -> Arc<Engine> {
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

fn doc(uri: &str, text: &str) -> SourceDoc {
    SourceDoc {
        uri: uri.into(),
        title: uri.into(),
        kind: DocKind::Text,
        language: None,
        text: text.into(),
    }
}

fn collection(engine: &Engine) -> Collection {
    engine
        .store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap()
}

async fn index(engine: &Arc<Engine>, docs: Vec<SourceDoc>) {
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(&collection(engine), docs.into(), &pipeline, |_, _| {})
        .await
        .unwrap();
}

async fn found(engine: &Arc<Engine>, query: &str) -> Vec<(String, bool, bool)> {
    let request = RetrieveRequest {
        collection: "docs".into(),
        query: query.into(),
        ..Default::default()
    };
    engine
        .retrieve(&request)
        .await
        .unwrap()
        .hits
        .into_iter()
        .map(|h| {
            (
                h.document_uri,
                h.dense_score.is_some(),
                h.keyword_score.is_some(),
            )
        })
        .collect()
}

async fn assert_searchable(engine: &Arc<Engine>, query: &str, uri: &str) {
    let hits = found(engine, query).await;
    assert!(
        hits.contains(&(uri.to_string(), true, true)),
        "{uri} is not found by both searches: {hits:?}"
    );
}

#[tokio::test]
async fn a_running_process_sees_what_another_one_indexes() {
    let dir = tempfile::tempdir().unwrap();
    let serve = process(dir.path());
    index(&serve, vec![doc("first.txt", "Aardvarks dig at night.")]).await;
    assert_searchable(&serve, "aardvarks", "first.txt").await;

    let cli = process(dir.path());
    index(&cli, vec![doc("second.txt", "Basilisks bask on rocks.")]).await;
    assert_searchable(&serve, "basilisks", "second.txt").await;

    index(&serve, vec![doc("third.txt", "Capybaras swim in rivers.")]).await;
    let later = process(dir.path());
    for (query, uri) in [
        ("aardvarks", "first.txt"),
        ("basilisks", "second.txt"),
        ("capybaras", "third.txt"),
    ] {
        for engine in [&serve, &cli, &later] {
            assert_searchable(engine, query, uri).await;
        }
    }
}

#[tokio::test]
async fn indexing_again_repairs_an_ingest_that_died_before_its_commit() {
    let dir = tempfile::tempdir().unwrap();
    let engine = process(dir.path());
    let text = "Dormice sleep through the winter.";
    index(&engine, vec![doc("d.txt", "An older note about dormice.")]).await;
    index(&engine, vec![doc("d.txt", text)]).await;

    let collection = collection(&engine);
    let document = engine.store.documents(&collection.id).unwrap().remove(0);
    let index_id = engine.store.indexes(&collection.id).unwrap()[0].id.clone();
    let drafts: Vec<_> = engine
        .store
        .chunks_for_document(&index_id, &document.id)
        .unwrap()
        .into_iter()
        .map(|c| lumen_core::types::ChunkDraft {
            start: c.start,
            end: c.end,
            text: c.text,
            heading_path: c.heading_path,
        })
        .collect();
    engine
        .store
        .replace_chunks(&index_id, &document.id, &drafts)
        .unwrap();

    index(&engine, vec![doc("d.txt", text)]).await;
    assert_searchable(&engine, "dormice", "d.txt").await;
}

#[tokio::test]
async fn one_unreadable_line_does_not_end_an_mcp_session() {
    let dir = tempfile::tempdir().unwrap();
    let engine = process(dir.path());
    let input: &[u8] = b"\xff\xfe\n\n{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}";
    let mut output = Vec::new();
    lumen_server::mcp::serve_lines(&engine, input, &mut output)
        .await
        .unwrap();
    let replies: Vec<serde_json::Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 2, "{replies:?}");
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[1]["id"], 7);
}

#[test]
fn a_saved_calibration_reaches_every_process_and_keeps_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let (serve, mcp) = (process(dir.path()), process(dir.path()));
    let with = |threshold: f32| Calibration {
        threshold,
        calibrated: true,
        ..Calibration::default()
    };
    serve.set_calibration(with(0.25)).unwrap();
    assert_eq!(mcp.calibration().threshold, 0.25);
    serve.set_collection_calibration("a", with(0.5)).unwrap();
    mcp.set_collection_calibration("b", with(0.75)).unwrap();
    for engine in [&serve, &mcp] {
        assert_eq!(engine.calibration_for("a").threshold, 0.5);
        assert_eq!(engine.calibration_for("b").threshold, 0.75);
        assert_eq!(engine.calibration_for("c").threshold, 0.25);
    }
}
