use std::collections::HashMap;
use std::sync::LazyLock;

use lumen_core::Result;
use lumen_core::events::EvidenceSpan;
use lumen_core::pack::Source;
use lumen_core::text::{CharMap, char_slice, mentions, token_count};
use lumen_core::types::{Chunk, Symbol, SymbolKind};
use lumen_store::Store;
use regex::Regex;

mod imports;
use imports::Target;

pub const BODY_CHARS: usize = 1200;
const MAX_RESOLVED: usize = 2;
const MAX_NAMED: usize = 64;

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
    target: Option<Target>,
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

static PATH_MOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"#\[path\s*=\s*"([^"]+)"\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;"#)
        .expect("path attribute regex")
});

fn path_target(declaring: &str, relative: &str) -> String {
    let mut parts: Vec<&str> = declaring.split(['/', '\\']).collect();
    parts.pop();
    for part in relative.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

fn path_modules(files: &[(String, String)], module: &str) -> Vec<String> {
    files
        .iter()
        .flat_map(|(uri, text)| {
            PATH_MOD
                .captures_iter(text)
                .filter(|c| &c[2] == module)
                .map(|c| path_target(uri, &c[1]))
        })
        .collect()
}

fn reexported(files: &[(String, String)], alias: &str) -> Option<(String, Option<String>)> {
    let pattern = format!(
        r"\bpub(?:\([^)]*\))?\s+use\s+[^;]*?\b(\w+)\s+as\s+{}\b[^;]*;",
        regex::escape(alias)
    );
    let statement = Regex::new(&pattern).ok()?;
    files.iter().find_map(|(_, text)| {
        let c = statement.captures(text)?;
        let original = c[1].to_string();
        let module = module(&c[0], &original);
        Some((original, module))
    })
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

fn references(
    query: &str,
    source: &Source,
    symbols: &[Symbol],
    uri: &str,
    language: Option<&str>,
) -> Vec<Reference> {
    let query = query.to_lowercase();
    let mut found: Vec<(bool, Reference)> = symbols
        .iter()
        .filter(|s| s.kind != SymbolKind::Item && s.start >= source.start && s.end <= source.end)
        .map(|s| (mentions(&query, &s.name.to_lowercase()), s))
        .filter(|(asked, s)| *asked || s.kind == SymbolKind::Stub)
        .filter_map(|(asked, s)| {
            let owner = (s.kind == SymbolKind::Stub)
                .then(|| owner(s, symbols))
                .flatten();
            let declaration = (s.kind == SymbolKind::Use)
                .then(|| char_slice(&source.text, s.start - source.start, s.end - source.start));
            let imported = |d: &str| imports::target(language?, uri, d);
            Some((
                asked,
                Reference {
                    name: s.name.clone(),
                    owner,
                    module: declaration
                        .filter(|_| !imports::by_path(language))
                        .and_then(|d| module(d, &s.name)),
                    target: match declaration.filter(|_| imports::by_path(language)) {
                        Some(d) => Some(imported(d)?),
                        None => None,
                    },
                },
            ))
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
    language: Option<&str>,
    reference: &Reference,
    sources: &[Source],
) -> Result<Option<Resolved>> {
    if let Some(found) = resolve_named(store, collection_id, language, reference, sources)? {
        return Ok(Some(found));
    }
    let files = store.documents_containing(collection_id, &format!(" as {}", reference.name))?;
    let original = match (&reference.target, language) {
        (Some(target), Some(language)) => {
            imports::renamed(&files, language, target, &reference.name).map(|(name, target)| {
                Reference {
                    name,
                    owner: None,
                    module: None,
                    target: Some(target),
                }
            })
        }
        _ => reexported(&files, &reference.name).map(|(name, module)| Reference {
            name,
            owner: reference.owner.clone(),
            module,
            target: None,
        }),
    };
    match original {
        Some(original) => resolve_named(store, collection_id, language, &original, sources),
        None => Ok(None),
    }
}

fn resolve_named(
    store: &Store,
    collection_id: &str,
    language: Option<&str>,
    reference: &Reference,
    sources: &[Source],
) -> Result<Option<Resolved>> {
    let mut mapped: Option<Vec<String>> = None;
    let mut bodies = match &reference.target {
        None => store.symbol_bodies(collection_id, &reference.name, language, 8)?,
        Some(target) => {
            let mut inside = Vec::new();
            for body in store.symbol_bodies(collection_id, &reference.name, language, MAX_NAMED)? {
                let uri = store.document(&body.0)?.map(|d| d.uri);
                if let Some(rank) = uri.and_then(|uri| target.rank(&uri)) {
                    inside.push((rank, body));
                }
            }
            inside.sort_by_key(|(rank, _)| *rank);
            inside.into_iter().map(|(_, body)| body).collect()
        }
    };
    for (document_id, revision, symbol) in bodies.drain(..) {
        if covered(sources, &document_id, &symbol) {
            continue;
        }
        if let Some(module) = &reference.module {
            let Some(uri) = store.document(&document_id)?.map(|d| d.uri) else {
                continue;
            };
            if !in_module(&uri, module) {
                if mapped.is_none() {
                    let files = store.documents_containing(collection_id, "#[path")?;
                    mapped = Some(path_modules(&files, module));
                }
                if !mapped
                    .as_ref()
                    .is_some_and(|m| m.contains(&uri.replace('\\', "/")))
                {
                    continue;
                }
            }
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
        let Some(document) = store.document(&source.document_id)? else {
            continue;
        };
        let language = document.language;
        resolved.extend(
            references(query, source, &symbols, &document.uri, language.as_deref())
                .into_iter()
                .map(|r| (language.clone(), r)),
        );
    }
    let mut added = 0;
    for (language, reference) in resolved {
        if added == MAX_RESOLVED {
            break;
        }
        let Some((document_id, revision, symbol, text)) = resolve(
            store,
            collection_id,
            language.as_deref(),
            &reference,
            sources,
        )?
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

    fn indexed(files: &[(&str, &str)]) -> (tempfile::TempDir, Store, String, Vec<Source>) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let collection = store
            .create_collection("code", LlmPolicy::LocalOnly)
            .unwrap();
        let sources = files
            .iter()
            .map(|(uri, text)| {
                let doc = SourceDoc {
                    uri: (*uri).into(),
                    title: (*uri).into(),
                    kind: DocKind::Code,
                    language: lumen_ingest::load::classify(uri.as_ref())
                        .and_then(|(_, language)| language)
                        .map(str::to_string),
                    text: (*text).into(),
                };
                let (document, _) = store.upsert_document(&collection.id, &doc).unwrap();
                store
                    .put_symbols(
                        &document.id,
                        document.revision,
                        &lumen_ingest::symbols::document_symbols(&doc).unwrap(),
                    )
                    .unwrap();
                Source {
                    tag: "S1".into(),
                    document_id: document.id,
                    revision: 1,
                    chunk_ids: vec!["c1".into()],
                    start: 0,
                    end: text.chars().count(),
                    text: (*text).into(),
                    tokens: 1,
                    score: 1.0,
                }
            })
            .collect();
        (dir, store, collection.id, sources)
    }

    fn expanded(store: &Store, collection_id: &str, question: &str, from: &Source) -> Vec<Source> {
        let mut sources = vec![from.clone()];
        expand(
            store,
            collection_id,
            "i",
            question,
            &mut sources,
            &mut HashMap::new(),
        )
        .unwrap();
        sources
    }

    #[test]
    fn an_import_resolves_only_inside_its_module() {
        let (_dir, store, collection, files) = indexed(&[
            ("src/other.rs", "fn helper() {\n    0\n}\n"),
            ("src/model.rs", "fn helper() {\n    let x = 1;\n    x\n}\n"),
            ("src/main.rs", "use crate::model::helper;\n"),
            ("src/io.rs", "use tokio::sync::helper;\n"),
        ]);
        let sources = expanded(&store, &collection, "what does helper do", &files[2]);
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[1].document_id, files[1].document_id);
        assert_eq!(
            expanded(&store, &collection, "what does helper do", &files[3]).len(),
            1
        );
    }

    #[test]
    fn path_attributes_and_renamed_reexports_resolve() {
        let (_dir, store, collection, files) = indexed(&[
            (
                "src/lib.rs",
                "#[path = \"impls/real_model.rs\"]\nmod model;\npub use model::start as launch;\n",
            ),
            (
                "src/impls/real_model.rs",
                "pub fn helper() {\n    let x = 1;\n    x\n}\n\npub fn start() {\n    let y = 2;\n    y\n}\n",
            ),
            ("src/other.rs", "fn helper() {\n    0\n}\n"),
            ("src/main.rs", "use crate::model::helper;\n"),
            ("src/app.rs", "use crate::launch;\n"),
            (
                "src/net.rs",
                "pub use sse_stream::Error as SseError;\nuse crate::SseError;\n",
            ),
        ]);
        let helper = expanded(&store, &collection, "what does helper do", &files[3]);
        assert_eq!(helper.len(), 2);
        assert_eq!(helper[1].document_id, files[1].document_id);
        assert!(helper[1].text.contains("let x = 1"));
        let launch = expanded(&store, &collection, "what does launch do", &files[4]);
        assert_eq!(launch.len(), 2);
        assert!(launch[1].text.contains("pub fn start"));
        assert_eq!(
            expanded(&store, &collection, "what is SseError", &files[5]).len(),
            1
        );
    }

    #[test]
    fn a_python_import_resolves_to_the_file_it_names() {
        let helper =
            |value: usize| format!("def helper():\n    \"\"\"Helps.\"\"\"\n    return {value}\n");
        let (near, far, short) = (helper(1), helper(2), "def helper(): return 3\n");
        let (_dir, store, collection, files) = indexed(&[
            ("src/app/model.py", &near),
            ("src/other/model.py", &far),
            ("src/app/rest.py", short),
            ("src/app/model.rs", "fn helper() { 4 }\n"),
            ("src/app/main.py", "from .model import helper\n"),
            ("src/run.py", "from other.model import (\n    helper,\n)\n"),
            ("src/net.py", "from requests import helper\n"),
        ]);
        let question = "what does helper do";
        for (from, to) in [(4, 0), (5, 1)] {
            let sources = expanded(&store, &collection, question, &files[from]);
            assert_eq!(sources.len(), 2, "{from}");
            assert_eq!(sources[1].document_id, files[to].document_id);
        }
        assert_eq!(expanded(&store, &collection, question, &files[6]).len(), 1);
    }

    #[test]
    fn a_typescript_import_resolves_to_the_file_it_names() {
        let (_dir, store, collection, files) = indexed(&[
            (
                "web/src/model.ts",
                "export const load = () => {\n  return 1;\n};\n",
            ),
            (
                "web/src/lib/api.tsx",
                "export function load() {\n  return <p>two</p>;\n}\n",
            ),
            ("web/src/app.ts", "import { load } from \"./model\";\n"),
            ("web/src/view.tsx", "import { load } from \"@/lib/api\";\n"),
            ("web/src/net.ts", "import { load } from \"js-yaml\";\n"),
        ]);
        let question = "what does load do";
        for (from, to) in [(2, 0), (3, 1)] {
            let sources = expanded(&store, &collection, question, &files[from]);
            assert_eq!(sources.len(), 2, "{from}");
            assert_eq!(sources[1].document_id, files[to].document_id);
        }
        assert_eq!(expanded(&store, &collection, question, &files[4]).len(), 1);
    }

    #[test]
    fn a_renamed_reexport_leads_to_the_original_function() {
        let (_dir, store, collection, files) = indexed(&[
            ("pkg/model.py", "def start():\n    return 1\n"),
            ("pkg/__init__.py", "from .model import start as launch\n"),
            ("main.py", "from pkg import launch\n"),
            (
                "lib/model.ts",
                "export function start() {\n  return 1;\n}\n",
            ),
            (
                "lib/index.ts",
                "export { start as launch } from \"./model\";\n",
            ),
            ("main.ts", "import { launch } from \"./lib\";\n"),
        ]);
        for (from, to) in [(2, 0), (5, 3)] {
            let sources = expanded(&store, &collection, "what does launch do", &files[from]);
            assert_eq!(sources.len(), 2, "{from}");
            assert_eq!(sources[1].document_id, files[to].document_id);
        }
    }

    #[test]
    fn a_method_without_a_body_resolves_to_a_class_of_its_type() {
        let (_dir, store, collection, files) = indexed(&[
            (
                "a.py",
                "class Check(Protocol):\n    def run(self) -> int: ...\n",
            ),
            ("b.py", "class Other:\n    def run(self): return 0\n"),
            (
                "c.py",
                "class Local(Check):\n    def run(self):\n        return 1\n",
            ),
            ("a.ts", "interface Check {\n  run(): number;\n}\n"),
            ("b.ts", "class Other { run() { return 0; } }\n"),
            (
                "c.ts",
                "class Local implements Check {\n  run() {\n    return 1;\n  }\n}\n",
            ),
        ]);
        for (from, to) in [(0, 2), (3, 5)] {
            let sources = expanded(&store, &collection, "how does it work", &files[from]);
            assert_eq!(sources.len(), 2, "{from}");
            assert_eq!(sources[1].document_id, files[to].document_id);
        }
    }

    #[test]
    fn a_rust_import_never_resolves_to_another_language() {
        let (_dir, store, collection, files) = indexed(&[
            ("src/model.py", "def helper(): return 1\n"),
            ("src/main.rs", "use crate::model::helper;\n"),
        ]);
        assert_eq!(
            expanded(&store, &collection, "what does helper do", &files[1]).len(),
            1
        );
    }

    #[test]
    fn a_python_source_cut_after_its_signature_grows_to_the_body() {
        let text = "def run(a):\n    \"\"\"Runs.\"\"\"\n    return a + 1\n";
        for cut in ["def run(a):", "def run(a):\n    \"\"\"Runs.\"\"\""] {
            let text = if cut.ends_with(':') {
                text.replace("    \"\"\"Runs.\"\"\"\n", "")
            } else {
                text.to_string()
            };
            let (_dir, store, collection, files) = indexed(&[("a.py", &text)]);
            let from = Source {
                end: cut.len(),
                text: cut.into(),
                ..files[0].clone()
            };
            let sources = expanded(&store, &collection, "anything", &from);
            assert!(sources[0].text.ends_with("return a + 1"), "{cut}");
        }
    }

    #[test]
    fn path_targets_join_the_declaring_directory() {
        assert_eq!(path_target("src/lib.rs", "impls/m.rs"), "src/impls/m.rs");
        assert_eq!(path_target("src/a/mod.rs", "../b.rs"), "src/b.rs");
        assert_eq!(path_target("src\\x.rs", "./y.rs"), "src/y.rs");
        let files = vec![(
            "crates/t/src/auth.rs".to_string(),
            "#[cfg(test)]\n#[path = \"auth_tests.rs\"]\nmod tests;\n".to_string(),
        )];
        assert_eq!(
            path_modules(&files, "tests"),
            ["crates/t/src/auth_tests.rs"]
        );
        assert!(path_modules(&files, "auth").is_empty());
        let reexports = vec![(
            "src/lib.rs".to_string(),
            "pub(crate) use self::inner::{Real as Alias, Other};\n".to_string(),
        )];
        assert_eq!(
            reexported(&reexports, "Alias"),
            Some(("Real".to_string(), Some("inner".to_string())))
        );
        assert_eq!(reexported(&reexports, "Other"), None);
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
