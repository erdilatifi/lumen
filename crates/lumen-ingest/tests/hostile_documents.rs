use lumen_core::config::{ChunkerKind, PipelineConfig};
use lumen_core::traits::{EmbedKind, Embedder};
use lumen_core::types::SourceDoc;
use lumen_ingest::symbols::document_symbols;
use lumen_ingest::{build_chunker, uploaded};
use std::sync::Arc;

struct NoEmbedder;

impl Embedder for NoEmbedder {
    fn id(&self) -> &str {
        "none"
    }

    fn dim(&self) -> usize {
        1
    }

    fn embed(&self, texts: &[String], _kind: EmbedKind) -> lumen_core::Result<Vec<Vec<f32>>> {
        Ok(vec![vec![1.0]; texts.len()])
    }
}

fn read(name: &str, body: &str) -> SourceDoc {
    uploaded(name, body.as_bytes()).unwrap().unwrap()
}

#[test]
fn a_deeply_nested_page_is_read_without_exhausting_the_stack() {
    let page = format!(
        "<main>{}<p hidden>secret</p><script>x()</script><p>needle</p>",
        "<div>".repeat(20_000)
    );
    let doc = read("deep.html", &page);
    assert_eq!(doc.text, "needle");
}

#[test]
fn a_nested_table_is_indexed_once() {
    let inner = "<table><tr><td>innermost</td></tr></table>";
    let middle = format!("<table><tr><td>middle {inner}</td></tr></table>");
    let page = format!("<main><table><tr><td>outer {middle}</td></tr></table></main>");
    let doc = read("layout.html", &page);
    assert_eq!(doc.text.matches("innermost").count(), 1, "{}", doc.text);
    assert_eq!(doc.text.matches("middle").count(), 1, "{}", doc.text);
}

#[test]
fn deeply_nested_rust_is_chunked_without_exhausting_the_stack() {
    let modules = format!("{}{}", "mod a{".repeat(20_000), "}".repeat(20_000));
    let uses = format!("use a::{}b{};", "{".repeat(20_000), "}".repeat(20_000));
    let mut config = PipelineConfig::default();
    config.chunker.kind = ChunkerKind::Code;
    let chunker = build_chunker(&config, Arc::new(NoEmbedder));
    for source in [modules, uses] {
        let doc = read("deep.rs", &source);
        assert!(!chunker.chunk(&doc).is_empty());
        document_symbols(&doc);
    }
}

#[test]
fn deeply_nested_python_and_typescript_do_not_exhaust_the_stack() {
    let depth = 2_000;
    let classes: String = (0..depth)
        .map(|i| format!("{}class A:\n", " ".repeat(i)))
        .collect();
    let lists = format!("x = {}{}\n", "[".repeat(20_000), "]".repeat(20_000));
    let modules = format!("{}{}", "namespace a {".repeat(20_000), "}".repeat(20_000));
    let types = format!("type A = {}{};", "{a:".repeat(20_000), "}".repeat(20_000));
    for (name, source) in [
        ("deep.py", &classes),
        ("lists.py", &lists),
        ("deep.ts", &modules),
        ("deep.tsx", &modules),
        ("types.ts", &types),
    ] {
        document_symbols(&read(name, source)).expect(name);
    }
}
