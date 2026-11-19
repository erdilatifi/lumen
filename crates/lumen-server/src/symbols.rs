use std::collections::HashMap;

use lumen_core::Result;
use lumen_core::events::EvidenceSpan;
use lumen_core::pack::Source;
use lumen_core::text::{CharMap, char_slice, mentions, token_count};
use lumen_core::types::{Chunk, Symbol, SymbolKind};
use lumen_store::Store;

pub const BODY_CHARS: usize = 1200;
const MAX_RESOLVED: usize = 2;

fn capped_end(text: &str, start: usize, end: usize) -> usize {
    if end - start <= BODY_CHARS {
        return end;
    }
    let window = char_slice(text, start, start + BODY_CHARS);
    match window.rfind('\n') {
        Some(byte) if byte > 0 => start + CharMap::new(window).to_char(byte),
        _ => start + BODY_CHARS,
    }
}

fn cut_header<'a>(source: &Source, symbols: &'a [Symbol]) -> Option<&'a Symbol> {
    symbols
        .iter()
        .filter(|s| {
            s.kind == SymbolKind::Item
                && s.head_end > source.start
                && s.head_end <= source.end
                && s.end > source.end
        })
        .max_by_key(|s| s.head_end)
}

struct Reference {
    name: String,
    owner: Option<String>,
    module: Option<String>,
}

fn module(declaration: &str, name: &str) -> Option<String> {
    let cut = declaration
        .find('{')
        .or_else(|| declaration.rfind(&format!("::{name}")).map(|p| p + 2))?;
    declaration[..cut]
        .split("::")
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .last()?
        .split_whitespace()
        .last()
        .filter(|w| !matches!(*w, "use" | "crate" | "self" | "super"))
        .map(str::to_string)
}

fn in_module(uri: &str, module: &str) -> bool {
    uri.split(['/', '\\'])
        .any(|part| part.split('.').next() == Some(module))
}

fn owner(symbol: &Symbol, symbols: &[Symbol]) -> Option<String> {
    symbols
        .iter()
        .filter(|s| {
            s.kind == SymbolKind::Item
                && s.start <= symbol.start
                && s.end >= symbol.end
                && s != &symbol
        })
        .min_by_key(|s| s.end - s.start)
        .map(|s| s.name.clone())
}

fn references(query: &str, source: &Source, symbols: &[Symbol]) -> Vec<Reference> {
    let query = query.to_lowercase();
    let mut found: Vec<(bool, Reference)> = symbols
        .iter()
        .filter(|s| s.kind != SymbolKind::Item && s.start >= source.start && s.end <= source.end)
        .map(|s| (mentions(&query, &s.name.to_lowercase()), s))
        .filter(|(asked, s)| *asked || s.kind == SymbolKind::Stub)
        .map(|(asked, s)| {
            let owner = (s.kind == SymbolKind::Stub)
                .then(|| owner(s, symbols))
                .flatten();
            let module = (s.kind == SymbolKind::Use)
                .then(|| {
                    let declaration =
                        char_slice(&source.text, s.start - source.start, s.end - source.start);
                    module(declaration, &s.name)
                })
                .flatten();
            (
                asked,
                Reference {
                    name: s.name.clone(),
                    owner,
                    module,
                },
            )
        })
        .collect();
    found.sort_by_key(|(asked, _)| !asked);
    found.into_iter().map(|(_, r)| r).collect()
}

fn names(head: &str, word: &str) -> bool {
    head.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|w| w == word)
}

fn implements(
    store: &Store,
    document_id: &str,
    revision: u32,
    text: &str,
    body: &Symbol,
    owner: &str,
) -> Result<bool> {
    Ok(store
        .symbols_within(document_id, revision, (body.start, body.end))?
        .iter()
        .filter(|s| {
            s.kind == SymbolKind::Item && s.start <= body.start && s.end >= body.end && s != &body
        })
        .any(|s| names(char_slice(text, s.start, s.head_end), owner)))
}

fn covered(sources: &[Source], document_id: &str, symbol: &Symbol) -> bool {
    sources
        .iter()
        .any(|s| s.document_id == document_id && s.start <= symbol.head_end && s.end >= symbol.end)
}

fn chunk(
    index_id: &str,
    document_id: &str,
    revision: u32,
    text: &str,
    span: (usize, usize),
) -> Chunk {
    let body = char_slice(text, span.0, span.1).to_string();
    Chunk {
        id: format!("sym-{document_id}-{}-{}", span.0, span.1),
        index_id: index_id.to_string(),
        document_id: document_id.to_string(),
        revision,
        ordinal: -1,
        start: span.0,
        end: span.1,
        heading_path: Vec::new(),
        tokens: token_count(&body),
        text: body,
    }
}

type Resolved = (String, u32, Symbol, String);

fn resolve(
    store: &Store,
    collection_id: &str,
    reference: &Reference,
    sources: &[Source],
) -> Result<Option<Resolved>> {
    for (document_id, revision, symbol) in store.symbol_bodies(collection_id, &reference.name, 8)? {
        if covered(sources, &document_id, &symbol) {
            continue;
        }
        if let Some(module) = &reference.module
            && !store
                .document(&document_id)?
                .is_some_and(|d| in_module(&d.uri, module))
        {
            continue;
        }
        let Some(text) = store.document_text_at(&document_id, revision)? else {
            continue;
        };
        let owned = match &reference.owner {
            Some(owner) => implements(store, &document_id, revision, &text, &symbol, owner)?,
            None => true,
        };
        if owned {
            return Ok(Some((document_id, revision, symbol, text)));
        }
    }
    Ok(None)
}

pub fn expand(
    store: &Store,
    collection_id: &str,
    index_id: &str,
    query: &str,
    sources: &mut Vec<Source>,
    chunks: &mut HashMap<String, Chunk>,
) -> Result<()> {
    let mut resolved = Vec::new();
    for source in sources.iter_mut() {
        let symbols = store.symbols_within(
            &source.document_id,
            source.revision,
            (source.start, source.end),
        )?;
        if symbols.is_empty() {
            continue;
        }
        if let Some(symbol) = cut_header(source, &symbols)
            && let Some(text) = store.document_text_at(&source.document_id, source.revision)?
        {
            let end = capped_end(&text, source.end, symbol.end);
            let extra = chunk(
                index_id,
                &source.document_id,
                source.revision,
                &text,
                (source.end, end),
            );
            source.text.push_str(&extra.text);
            source.tokens = token_count(&source.text);
            source.end = end;
            source.chunk_ids.push(extra.id.clone());
            chunks.insert(extra.id.clone(), extra);
        }
        resolved.extend(references(query, source, &symbols));
    }
    let mut added = 0;
    for reference in resolved {
        if added == MAX_RESOLVED {
            break;
        }
        let Some((document_id, revision, symbol, text)) =
            resolve(store, collection_id, &reference, sources)?
        else {
            continue;
        };
        let end = capped_end(&text, symbol.start, symbol.end);
        let body = chunk(index_id, &document_id, revision, &text, (symbol.start, end));
        sources.push(Source {
            tag: format!("S{}", sources.len() + 1),
            document_id,
            revision,
            chunk_ids: vec![body.id.clone()],
            start: body.start,
            end: body.end,
            text: body.text.clone(),
            tokens: body.tokens,
            score: 0.0,
        });
        chunks.insert(body.id.clone(), body);
        added += 1;
    }
    Ok(())
}

pub fn declared_body(store: &Store, evidence: &[EvidenceSpan]) -> Option<String> {
    evidence.iter().find_map(|e| {
        let symbol = store
            .symbols_within(&e.document_id, e.revision, (e.start, e.end))
            .ok()?
            .into_iter()
            .filter(|s| s.kind == SymbolKind::Item && s.head_end < s.end)
            .find(|s| s.declares_only((e.start, e.end)))?;
        let text = store.document_text_at(&e.document_id, e.revision).ok()??;
        let end = capped_end(&text, symbol.head_end, symbol.end);
        Some(char_slice(&text, symbol.start, end).to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::types::SourceDoc;
    use lumen_core::types::{DocKind, LlmPolicy};

    const CODE: &str = "pub trait Check {\n    fn validate(&self) -> bool;\n}\n\nfn validate() {}\n\nimpl Check for Config {\n    /// Checks.\n    fn validate(&self) -> bool {\n        !self.name.is_empty()\n    }\n}\n\n/// Validates.\npub fn run(&self) -> Result<(), String> {\n    if self.name.is_empty() {\n        return Err(\"empty\".into());\n    }\n    Ok(())\n}\n";

    fn source(start: usize, end: usize, document_id: &str) -> Source {
        Source {
            tag: "S1".into(),
            document_id: document_id.into(),
            revision: 1,
            chunk_ids: vec!["c1".into()],
            start,
            end,
            text: char_slice(CODE, start, end).into(),
            tokens: 1,
            score: 1.0,
        }
    }

    fn store() -> (tempfile::TempDir, Store, String, String) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let collection = store
            .create_collection("code", LlmPolicy::LocalOnly)
            .unwrap();
        let doc = SourceDoc {
            uri: "src/lib.rs".into(),
            title: "lib.rs".into(),
            kind: DocKind::Code,
            language: Some("rust".into()),
            text: CODE.into(),
        };
        let (document, _) = store.upsert_document(&collection.id, &doc).unwrap();
        store
            .put_symbols(
                &document.id,
                document.revision,
                &lumen_ingest::symbols::rust_symbols(CODE),
            )
            .unwrap();
        (dir, store, collection.id, document.id)
    }

    #[test]
    fn long_bodies_are_cut_at_a_line_boundary() {
        let text = format!("{}\n{}", "a".repeat(BODY_CHARS - 10), "b".repeat(40));
        assert_eq!(capped_end(&text, 0, text.chars().count()), BODY_CHARS - 10);
        assert_eq!(capped_end("short", 0, 5), 5);
    }

    #[test]
    fn a_source_cut_after_a_signature_grows_to_the_body() {
        let (_dir, store, collection, document) = store();
        let head = CODE.find("pub fn run").unwrap();
        let line_end = head + CODE[head..].find('\n').unwrap() + 1;
        let mut sources = vec![source(0, line_end, &document)];
        let mut chunks = HashMap::new();
        expand(
            &store,
            &collection,
            "i",
            "anything",
            &mut sources,
            &mut chunks,
        )
        .unwrap();
        assert_eq!(sources[0].end, CODE.chars().count() - 1);
        assert!(sources[0].text.ends_with("Ok(())\n}"));
        assert_eq!(chunks.len(), 1);
    }

    #[test]
    fn a_trait_stub_resolves_only_inside_an_impl_of_its_trait() {
        let (_dir, store, collection, document) = store();
        let mut sources = vec![source(0, CODE.find("}\n").unwrap() + 1, &document)];
        let mut chunks = HashMap::new();
        expand(
            &store,
            &collection,
            "i",
            "how is validate done",
            &mut sources,
            &mut chunks,
        )
        .unwrap();
        assert_eq!(sources.len(), 2);
        assert!(sources[1].text.starts_with("/// Checks."));
        assert_eq!(sources[1].tag, "S2");
    }

    #[test]
    fn imports_name_their_closest_module() {
        assert_eq!(
            module("use crate::model::{Config, Tool as T};", "Tool").as_deref(),
            Some("model")
        );
        assert_eq!(
            module("pub use self::server::Server;", "Server").as_deref(),
            Some("server")
        );
        assert_eq!(
            module("use a::Tool as ToolX;", "Tool").as_deref(),
            Some("a")
        );
        assert_eq!(module("use crate::Config;", "Config"), None);
        assert_eq!(module("use Config;", "Config"), None);
        assert!(in_module("src/model/tool.rs", "model"));
        assert!(in_module("src\\model.rs", "model"));
        assert!(!in_module("src/other.rs", "model"));
    }

    #[test]
    fn an_import_resolves_only_inside_its_module() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let collection = store
            .create_collection("code", LlmPolicy::LocalOnly)
            .unwrap();
        let mut ids = Vec::new();
        for (uri, text) in [
            ("src/other.rs", "fn helper() {\n    0\n}\n"),
            ("src/model.rs", "fn helper() {\n    let x = 1;\n    x\n}\n"),
            ("src/main.rs", "use crate::model::helper;\n"),
            ("src/io.rs", "use tokio::sync::helper;\n"),
        ] {
            let doc = SourceDoc {
                uri: uri.into(),
                title: uri.into(),
                kind: DocKind::Code,
                language: Some("rust".into()),
                text: text.into(),
            };
            let (document, _) = store.upsert_document(&collection.id, &doc).unwrap();
            store
                .put_symbols(
                    &document.id,
                    document.revision,
                    &lumen_ingest::symbols::rust_symbols(text),
                )
                .unwrap();
            ids.push((document.id, text));
        }
        let user = |(id, text): &(String, &str)| Source {
            tag: "S1".into(),
            document_id: id.clone(),
            revision: 1,
            chunk_ids: vec!["c1".into()],
            start: 0,
            end: text.chars().count(),
            text: (*text).into(),
            tokens: 1,
            score: 1.0,
        };
        let mut sources = vec![user(&ids[2])];
        let mut chunks = HashMap::new();
        expand(
            &store,
            &collection.id,
            "i",
            "what does helper do",
            &mut sources,
            &mut chunks,
        )
        .unwrap();
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[1].document_id, ids[1].0);
        let mut sources = vec![user(&ids[3])];
        expand(
            &store,
            &collection.id,
            "i",
            "what does helper do",
            &mut sources,
            &mut chunks,
        )
        .unwrap();
        assert_eq!(sources.len(), 1);
    }

    #[test]
    fn evidence_on_a_signature_reads_the_body() {
        let (_dir, store, _, document) = store();
        let head = CODE.find("pub fn run").unwrap();
        let span = EvidenceSpan {
            source_tag: "S1".into(),
            document_id: document,
            revision: 1,
            start: head,
            end: head + 20,
            text: String::new(),
            score: 1.0,
        };
        let body = declared_body(&store, &[span]).unwrap();
        assert!(body.contains("return Err"));
    }
}
