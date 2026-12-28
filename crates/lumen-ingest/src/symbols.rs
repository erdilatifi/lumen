use lumen_core::text::CharMap;
use lumen_core::types::{DocKind, SourceDoc, Symbol, SymbolKind};
use tree_sitter::{Language, Node, Parser};

mod python;
mod typescript;

const NESTED: &[&str] = &["impl_item", "trait_item", "mod_item"];
const MAX_DEPTH: usize = 64;

pub fn rust_symbols(text: &str) -> Vec<Symbol> {
    parsed(text, tree_sitter_rust::LANGUAGE.into(), walk)
}

pub fn python_symbols(text: &str) -> Vec<Symbol> {
    parsed(text, tree_sitter_python::LANGUAGE.into(), python::walk)
}

pub fn typescript_symbols(text: &str, jsx: bool) -> Vec<Symbol> {
    let language = if jsx {
        tree_sitter_typescript::LANGUAGE_TSX
    } else {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT
    };
    parsed(text, language.into(), typescript::walk)
}

pub fn document_symbols(doc: &SourceDoc) -> Option<Vec<Symbol>> {
    if doc.kind != DocKind::Code {
        return None;
    }
    match doc.language.as_deref()? {
        "rust" => Some(rust_symbols(&doc.text)),
        "python" => Some(python_symbols(&doc.text)),
        "typescript" => {
            let jsx = doc.uri.to_ascii_lowercase().ends_with(".tsx");
            Some(typescript_symbols(&doc.text, jsx))
        }
        _ => None,
    }
}

fn parsed(
    text: &str,
    language: Language,
    walk: fn(Node, &str, &mut Vec<Raw>, usize),
) -> Vec<Symbol> {
    let mut parser = Parser::new();
    if parser.set_language(&language).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else {
        return Vec::new();
    };
    let map = CharMap::new(text);
    let mut out = Vec::new();
    walk(tree.root_node(), text, &mut out, 0);
    out.into_iter()
        .map(|(name, kind, (start, head_end, end))| Symbol {
            name,
            kind,
            start: map.to_char(start),
            head_end: map.to_char(head_end),
            end: map.to_char(end),
        })
        .collect()
}

type Raw = (String, SymbolKind, (usize, usize, usize));

fn walk(node: Node, text: &str, out: &mut Vec<Raw>, depth: usize) {
    for (child, start) in documented(node, outer_doc) {
        let end = child.end_byte();
        if child.kind() == "use_declaration" {
            let mut names = Vec::new();
            if let Some(arg) = child.child_by_field_name("argument") {
                imported(arg, text, &mut names, 0);
            }
            out.extend(
                names
                    .into_iter()
                    .map(|n| (n, SymbolKind::Use, (start, end, end))),
            );
            continue;
        }
        let Some((name, kind, head_end)) = declared(child, text) else {
            continue;
        };
        out.push((name, kind, (start, head_end, end)));
        if NESTED.contains(&child.kind())
            && depth < MAX_DEPTH
            && let Some(body) = child.child_by_field_name("body")
        {
            walk(body, text, out, depth + 1);
        }
    }
}

fn declared(node: Node, text: &str) -> Option<(String, SymbolKind, usize)> {
    let named = |field: &str| {
        node.child_by_field_name(field)
            .map(|n| text[n.byte_range()].to_string())
    };
    match node.kind() {
        "function_signature_item" => Some((named("name")?, SymbolKind::Stub, node.end_byte())),
        "impl_item" => Some((
            named("type")?,
            SymbolKind::Item,
            node.child_by_field_name("body")?.start_byte(),
        )),
        "macro_definition" => {
            let name = node.child_by_field_name("name")?;
            Some((
                text[name.byte_range()].to_string(),
                SymbolKind::Item,
                name.end_byte(),
            ))
        }
        "function_item" | "struct_item" | "enum_item" | "union_item" | "trait_item"
        | "mod_item" => {
            let body = node.child_by_field_name("body")?;
            Some((named("name")?, SymbolKind::Item, body.start_byte()))
        }
        _ => None,
    }
}

fn documented<'a>(node: Node<'a>, doc: impl Fn(Node<'a>) -> bool) -> Vec<(Node<'a>, usize)> {
    let mut cursor = node.walk();
    let mut lead = None;
    let mut out = Vec::new();
    for child in node.children(&mut cursor) {
        let start = *lead.get_or_insert(child.start_byte());
        if !doc(child) {
            lead = None;
        }
        if child.is_named() {
            out.push((child, start));
        }
    }
    out
}

fn outer_doc(node: Node) -> bool {
    match node.kind() {
        "attribute_item" => true,
        "line_comment" | "block_comment" => node.child_by_field_name("outer").is_some(),
        _ => false,
    }
}

fn imported(node: Node, text: &str, out: &mut Vec<String>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    match node.kind() {
        "identifier" => out.push(text[node.byte_range()].to_string()),
        "scoped_identifier" => {
            if let Some(name) = node.child_by_field_name("name") {
                out.push(text[name.byte_range()].to_string());
            }
        }
        "use_as_clause" => {
            if let Some(path) = node.child_by_field_name("path") {
                imported(path, text, out, depth + 1);
            }
        }
        "scoped_use_list" => {
            if let Some(list) = node.child_by_field_name("list") {
                imported(list, text, out, depth + 1);
            }
        }
        "use_list" => {
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                imported(child, text, out, depth + 1);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::text::char_slice;

    const SOURCE: &str = "use crate::model::{Config, Tool as T};\npub use self::server::Server;\n\n/// Checks the config.\n#[inline]\npub fn validate(&self) -> Result<(), String> {\n    Ok(())\n}\n\npub trait Handler {\n    fn call(&self) -> u8;\n    fn name(&self) -> &str {\n        \"h\"\n    }\n}\n\nimpl Handler for Server {\n    fn call(&self) -> u8 {\n        1\n    }\n}\n";

    fn find<'a>(symbols: &'a [Symbol], name: &str, kind: SymbolKind) -> &'a Symbol {
        symbols
            .iter()
            .find(|s| s.name == name && s.kind == kind)
            .unwrap_or_else(|| panic!("missing {name}"))
    }

    #[test]
    fn functions_keep_doc_comments_and_split_head_from_body() {
        let symbols = rust_symbols(SOURCE);
        let validate = find(&symbols, "validate", SymbolKind::Item);
        let head = char_slice(SOURCE, validate.start, validate.head_end);
        assert!(head.starts_with("/// Checks the config."));
        assert!(head.ends_with("Result<(), String> "));
        assert!(char_slice(SOURCE, validate.head_end, validate.end).starts_with('{'));
    }

    #[test]
    fn trait_stubs_and_imports_are_declarations() {
        let symbols = rust_symbols(SOURCE);
        let stub = find(&symbols, "call", SymbolKind::Stub);
        assert_eq!(stub.head_end, stub.end);
        assert!(stub.declares_only((stub.start, stub.end)));
        for name in ["Config", "Tool", "Server"] {
            find(&symbols, name, SymbolKind::Use);
        }
        assert!(!symbols.iter().any(|s| s.name == "T"));
    }

    #[test]
    fn nested_items_carry_bodies() {
        let symbols = rust_symbols(SOURCE);
        let bodies: Vec<_> = symbols
            .iter()
            .filter(|s| s.name == "call" && s.kind == SymbolKind::Item)
            .collect();
        assert_eq!(bodies.len(), 1);
        assert!(char_slice(SOURCE, bodies[0].head_end, bodies[0].end).contains('1'));
        find(&symbols, "name", SymbolKind::Item);
        find(&symbols, "Server", SymbolKind::Item);
    }

    #[test]
    fn body_spans_are_not_declaration_only() {
        let symbols = rust_symbols(SOURCE);
        let validate = find(&symbols, "validate", SymbolKind::Item);
        assert!(validate.declares_only((validate.start, validate.head_end)));
        assert!(!validate.declares_only((validate.start, validate.end)));
    }

    #[test]
    fn offsets_are_chars() {
        let text = "/// é\nfn f() {}\n";
        let f = &rust_symbols(text)[0];
        assert_eq!(char_slice(text, f.head_end, f.end), "{}");
    }
}
