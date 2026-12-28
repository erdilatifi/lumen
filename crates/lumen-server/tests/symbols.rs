use std::path::PathBuf;
use std::sync::Arc;

use lumen_core::config::PipelineConfig;
use lumen_core::types::{LlmPolicy, SymbolKind};
use lumen_ingest::load::load;
use lumen_ingest::{IngestSource, uploaded};
use lumen_server::retrieve::RetrieveRequest;
use lumen_server::{Engine, ServerConfig};
use serde_json::json;

const FILES: &[(&str, &str)] = &[
    (
        "main.py",
        "from .billing import settle\n\nPAYROLL = \"payroll invoices nightly\"\n",
    ),
    (
        "billing.py",
        "def settle(cart):\n    total = sum(cart)\n    return total * 2\n",
    ),
    (
        "main.ts",
        "import { settle } from \"./ledger\";\n\nconst GARDEN = \"garden tulips watering\";\n",
    ),
    (
        "ledger.ts",
        "export const settle = (cart: number[]) => {\n  return cart.length * 3;\n};\n",
    ),
];

fn engine(dir: &std::path::Path) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    pipeline.retrieval.dense = false;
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

#[tokio::test(flavor = "multi_thread")]
async fn broken_source_files_do_not_stop_an_import() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(&dir.path().join("data"));
    let collection = engine
        .store
        .create_collection("code", LlmPolicy::LocalOnly)
        .unwrap();
    let source = dir.path().join("source");
    std::fs::create_dir(&source).unwrap();
    let files: [(&str, &[u8]); 9] = [
        ("a.py", b"def (:\n  class\n\tdef x(\n"),
        ("b.py", b"from . import\nfrom import (\n"),
        ("c.ts", b"import { from './x';\nexport class {{{ <T<T<\n"),
        ("d.tsx", b"const A = () => <div><p></div>;\n"),
        ("e.ts", b"function \xff\xfe() { `${\n"),
        ("f.py", b"def nul():\n    return '\0'\n"),
        ("g.py", b""),
        ("h.rs", b"fn ( { impl for\n"),
        ("z.ts", b"export function whole() {\n  return 1;\n}\n"),
    ];
    for (name, bytes) in files {
        std::fs::write(source.join(name), bytes).unwrap();
    }
    let scratch = dir.path().join("scratch");
    let loaded = load(&IngestSource::Path(source), &scratch, &|_, _| {})
        .await
        .unwrap();
    let pipeline = engine.pipeline(None).unwrap();
    let report = engine
        .ingest(&collection, loaded, &pipeline, |_, _| {})
        .await
        .unwrap();
    assert_eq!(report.documents + report.skipped.len(), files.len());
    let documents = engine.store.documents(&collection.id).unwrap();
    let whole = documents
        .iter()
        .find(|d| d.uri.ends_with("z.ts"))
        .expect("the whole file is imported");
    let symbols = engine
        .store
        .symbols_within(&whole.id, whole.revision, (0, usize::MAX >> 1))
        .unwrap();
    assert_eq!(symbols[0].name, "whole");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ingested_import_leads_to_its_function_only_when_symbols_are_on() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let collection = engine
        .store
        .create_collection("code", LlmPolicy::LocalOnly)
        .unwrap();
    let docs: Vec<_> = FILES
        .iter()
        .map(|(name, text)| uploaded(name, text.as_bytes()).unwrap().unwrap())
        .collect();
    let pipeline = engine.pipeline(None).unwrap();
    engine
        .ingest(&collection, docs.into(), &pipeline, |_, _| {})
        .await
        .unwrap();
    for document in engine.store.documents(&collection.id).unwrap() {
        let symbols = engine
            .store
            .symbols_within(&document.id, document.revision, (0, usize::MAX >> 1))
            .unwrap();
        let expected = if document.uri.contains("main") {
            SymbolKind::Use
        } else {
            SymbolKind::Item
        };
        assert_eq!(symbols.len(), 1, "{}", document.uri);
        assert_eq!(symbols[0].name, "settle");
        assert_eq!(symbols[0].kind, expected);
    }
    for (words, body) in [
        ("payroll invoices nightly", "total * 2"),
        ("garden tulips watering", "cart.length * 3"),
    ] {
        for on in [None, Some(false), Some(true)] {
            let request: RetrieveRequest = serde_json::from_value(json!({
                "collection": "code",
                "query": format!("{words} settle"),
                "k": 1,
                "symbols": on,
            }))
            .unwrap();
            let sources = engine.retrieve(&request).await.unwrap().sources;
            assert!(sources[0].text.contains(words), "{:?}", sources[0].text);
            assert_eq!(
                sources[1..].iter().any(|s| s.text.contains(body)),
                on == Some(true),
                "{words} {on:?}"
            );
        }
    }
}
