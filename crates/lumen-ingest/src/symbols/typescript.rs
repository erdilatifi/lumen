use lumen_core::types::SymbolKind;
use tree_sitter::Node;

use super::{MAX_DEPTH, Raw, documented};

pub fn walk(node: Node, text: &str, out: &mut Vec<Raw>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for (child, start) in documented(node, |n| leads(n, text)) {
        match child.kind() {
            "import_statement" => imported(child, text, out),
            "export_statement" => {
                if child.child_by_field_name("source").is_some() {
                    imported(child, text, out);
                } else if let Some(inner) = child.child_by_field_name("declaration") {
                    declared(inner, start, text, out, depth);
                }
            }
            "expression_statement" => {
                if let Some(inner) = child
                    .named_child(0)
                    .filter(|n| n.kind() == "internal_module")
                {
                    declared(inner, start, text, out, depth);
                }
            }
            _ => declared(child, start, text, out, depth),
        }
    }
}

fn declared(node: Node, start: usize, text: &str, out: &mut Vec<Raw>, depth: usize) {
    let end = node.end_byte();
    let mut item = |field: &str, kind: SymbolKind, head_end: usize| {
        if let Some(name) = node.child_by_field_name(field) {
            let name = text[name.byte_range()].to_string();
            out.push((name, kind, (start, head_end, end)));
        }
    };
    let body = node.child_by_field_name("body");
    match (node.kind(), body) {
        ("method_signature" | "abstract_method_signature", _) => {
            item("name", SymbolKind::Stub, end);
        }
        (
            "function_declaration" | "generator_function_declaration" | "enum_declaration",
            Some(b),
        )
        | ("method_definition", Some(b)) => item("name", SymbolKind::Item, b.start_byte()),
        (
            "class_declaration"
            | "abstract_class_declaration"
            | "interface_declaration"
            | "internal_module"
            | "module",
            Some(b),
        ) => {
            item("name", SymbolKind::Item, b.start_byte());
            walk(b, text, out, depth + 1);
        }
        ("type_alias_declaration", _) => {
            if let Some(value) = node.child_by_field_name("value") {
                item("name", SymbolKind::Item, value.start_byte());
            }
        }
        ("public_field_definition", _) => {
            if let Some(b) = function_body(node) {
                item("name", SymbolKind::Item, b.start_byte());
            }
        }
        ("lexical_declaration" | "variable_declaration", _) => {
            let mut cursor = node.walk();
            for declarator in node.named_children(&mut cursor) {
                if let Some(b) = function_body(declarator)
                    && let Some(name) = declarator.child_by_field_name("name")
                {
                    let name = text[name.byte_range()].to_string();
                    out.push((name, SymbolKind::Item, (start, b.start_byte(), end)));
                }
            }
        }
        _ => {}
    }
}

fn function_body(node: Node) -> Option<Node> {
    node.child_by_field_name("value")
        .filter(|v| {
            matches!(
                v.kind(),
                "arrow_function" | "function_expression" | "generator_function"
            )
        })?
        .child_by_field_name("body")
}

fn leads(node: Node, text: &str) -> bool {
    node.kind() == "decorator"
        || (node.kind() == "comment" && text[node.byte_range()].starts_with("/**"))
}

fn imported(node: Node, text: &str, out: &mut Vec<Raw>) {
    let (start, end) = (node.start_byte(), node.end_byte());
    let mut push = |name: Node| {
        let name = text[name.byte_range()].to_string();
        if name != "default" {
            out.push((name, SymbolKind::Use, (start, end, end)));
        }
    };
    let mut cursor = node.walk();
    for clause in node.named_children(&mut cursor) {
        let mut inner = clause.walk();
        match clause.kind() {
            "import_clause" => {
                for part in clause.named_children(&mut inner) {
                    match part.kind() {
                        "identifier" => push(part),
                        "named_imports" => specifiers(part, &mut push),
                        _ => {}
                    }
                }
            }
            "export_clause" => specifiers(clause, &mut push),
            _ => {}
        }
    }
}

fn specifiers<'a>(list: Node<'a>, push: &mut impl FnMut(Node<'a>)) {
    let mut cursor = list.walk();
    for specifier in list.named_children(&mut cursor) {
        if let Some(name) = specifier.child_by_field_name("name") {
            push(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use lumen_core::text::char_slice;
    use lumen_core::types::Symbol;

    use super::super::typescript_symbols;
    use super::*;

    const SOURCE: &str = "import React, { useState as state, type Ref } from \"react\";\nimport * as path from \"path\";\nimport \"./side.css\";\nexport { launch as start, default } from \"./launch\";\nexport { local };\n\n/** Checks the é config. */\nexport async function validate(config: Config): Promise<boolean> {\n  return !!config.name;\n}\n\n// plain\nexport const twice = (x: number) => x * 2, limit = 3;\n\nexport interface Check {\n  /** Runs. */\n  run(): number;\n  name: string;\n}\n\nexport abstract class Base implements Check {\n  abstract stop(): void;\n  @log()\n  run(): number {\n    return 1;\n  }\n  private handle = () => {\n    this.stop();\n  };\n}\n\ntype Pair = { a: number };\nenum Mode { On, Off }\nnamespace inner {\n  export function deep() {\n    return 0;\n  }\n}\ndeclare function outside(): void;\nfunction over(a: string): void;\nfunction over(a: unknown): void {\n  use(a);\n}\nexport default class Panel {}\n";

    fn all(name: &str) -> Vec<Symbol> {
        typescript_symbols(SOURCE, false)
            .into_iter()
            .filter(|s| s.name == name)
            .collect()
    }

    fn kinds(name: &str) -> Vec<SymbolKind> {
        all(name).iter().map(|s| s.kind).collect()
    }

    fn parts(name: &str, at: usize) -> (&'static str, &'static str) {
        let s = &all(name)[at];
        (
            char_slice(SOURCE, s.start, s.head_end),
            char_slice(SOURCE, s.head_end, s.end),
        )
    }

    #[test]
    fn functions_keep_their_doc_comment_and_split_head_from_body() {
        let (head, body) = parts("validate", 0);
        assert!(head.starts_with("/** Checks the é config. */\nexport async function"));
        assert!(head.ends_with("Promise<boolean> "), "{head}");
        assert_eq!(body, "{\n  return !!config.name;\n}");
    }

    #[test]
    fn functions_held_by_a_name_are_items() {
        let (head, body) = parts("twice", 0);
        assert_eq!(head, "export const twice = (x: number) => ");
        assert!(body.starts_with("x * 2"));
        assert!(all("limit").is_empty());
        assert!(parts("handle", 0).1.contains("this.stop()"));
    }

    #[test]
    fn signatures_are_stubs_of_their_type() {
        assert_eq!(kinds("run"), [SymbolKind::Stub, SymbolKind::Item]);
        assert!(parts("run", 0).0.starts_with("/** Runs. */"));
        assert!(parts("run", 1).0.starts_with("@log()\n  run()"));
        assert_eq!(kinds("stop"), [SymbolKind::Stub]);
        assert_eq!(kinds("over"), [SymbolKind::Item]);
        for name in ["outside", "name"] {
            assert!(all(name).is_empty(), "{name}");
        }
    }

    #[test]
    fn types_and_nested_declarations_are_items() {
        for name in ["Check", "Base", "Pair", "Mode", "inner", "deep", "Panel"] {
            assert_eq!(kinds(name), [SymbolKind::Item], "{name}");
        }
        assert_eq!(parts("Pair", 0), ("type Pair = ", "{ a: number };"));
    }

    #[test]
    fn imports_and_reexports_keep_the_name_they_have_in_their_module() {
        for name in ["React", "useState", "Ref", "launch"] {
            assert_eq!(kinds(name), [SymbolKind::Use], "{name}");
        }
        for name in ["state", "path", "start", "default", "local"] {
            assert!(all(name).is_empty(), "{name}");
        }
    }

    #[test]
    fn markup_is_read_with_its_own_grammar() {
        let markup = "export function Panel() {\n  return <div>{title}</div>;\n}\nexport function after() {\n  return 1;\n}\n";
        let names = |text: &str, jsx: bool| -> Vec<String> {
            typescript_symbols(text, jsx)
                .into_iter()
                .map(|s| s.name)
                .collect()
        };
        assert_eq!(names(markup, true), ["Panel", "after"]);
        let cast = "function a() {\n  return <Foo>value;\n}\nfunction b() {}\n";
        assert_eq!(names(cast, false), ["a", "b"]);
    }

    #[test]
    fn a_broken_file_keeps_the_functions_around_the_damage() {
        let source = "export function before() {\n  return 1;\n}\nfunction (((\nexport const = ;\nexport function after() {\n  return 2;\n}\nclass Open {\n  run(";
        let names: Vec<_> = typescript_symbols(source, false)
            .into_iter()
            .map(|s| s.name)
            .collect();
        for name in ["before", "after"] {
            assert!(names.iter().any(|n| n == name), "{name} of {names:?}");
        }
    }
}
