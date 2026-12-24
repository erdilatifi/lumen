use lumen_core::types::SymbolKind;
use tree_sitter::Node;

use super::{MAX_DEPTH, Raw};

const BRANCHES: &[&str] = &[
    "if_statement",
    "elif_clause",
    "else_clause",
    "try_statement",
    "except_clause",
    "finally_clause",
    "block",
];

pub fn walk(node: Node, text: &str, out: &mut Vec<Raw>, depth: usize) {
    members(node, text, out, false, depth);
}

fn members(node: Node, text: &str, out: &mut Vec<Raw>, in_class: bool, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        match child.kind() {
            "import_from_statement" => imported(child, text, out),
            "function_definition" | "class_definition" | "decorated_definition" => {
                declared(child, text, out, in_class, depth);
            }
            kind if BRANCHES.contains(&kind) => members(child, text, out, in_class, depth + 1),
            _ => {}
        }
    }
}

fn declared(outer: Node, text: &str, out: &mut Vec<Raw>, in_class: bool, depth: usize) {
    let item = outer.child_by_field_name("definition").unwrap_or(outer);
    let (Some(name), Some(body)) = (
        item.child_by_field_name("name"),
        item.child_by_field_name("body"),
    ) else {
        return;
    };
    let class = item.kind() == "class_definition";
    let end = item.end_byte();
    let stub = in_class && !class && empty(body, text, abstract_method(outer, text));
    let (kind, head_end) = if stub {
        (SymbolKind::Stub, end)
    } else {
        (SymbolKind::Item, head_end(item, body))
    };
    let name = text[name.byte_range()].to_string();
    out.push((name, kind, (outer.start_byte(), head_end, end)));
    if class {
        members(body, text, out, true, depth + 1);
    }
}

fn statements(body: Node) -> Vec<Node> {
    let mut cursor = body.walk();
    body.named_children(&mut cursor)
        .filter(|n| n.kind() != "comment")
        .collect()
}

fn docstring(node: &Node) -> bool {
    node.kind() == "expression_statement"
        && node.named_child(0).is_some_and(|n| n.kind() == "string")
}

fn head_end(item: Node, body: Node) -> usize {
    if let [first, _, ..] = statements(body)[..]
        && docstring(&first)
    {
        return first.end_byte();
    }
    let mut cursor = item.walk();
    item.children(&mut cursor)
        .filter(|n| n.kind() == ":")
        .last()
        .map_or(body.start_byte(), |colon| colon.end_byte())
}

fn abstract_method(outer: Node, text: &str) -> bool {
    let mut cursor = outer.walk();
    outer
        .named_children(&mut cursor)
        .filter(|n| n.kind() == "decorator")
        .any(|n| {
            text[n.byte_range()]
                .trim_start_matches('@')
                .rsplit('.')
                .next()
                .is_some_and(|last| last.trim_end().starts_with("abstract"))
        })
}

fn empty(body: Node, text: &str, declared_abstract: bool) -> bool {
    let all = statements(body);
    let rest = &all[usize::from(all.first().is_some_and(docstring))..];
    let unwritten = |n: &Node| match n.kind() {
        "expression_statement" => n.named_child(0).is_some_and(|e| e.kind() == "ellipsis"),
        "raise_statement" => n.named_child(0).is_some_and(|e| {
            let raised = e.child_by_field_name("function").unwrap_or(e);
            &text[raised.byte_range()] == "NotImplementedError"
        }),
        _ => false,
    };
    if rest.is_empty() {
        return declared_abstract;
    }
    rest.iter()
        .all(|n| unwritten(n) || (declared_abstract && n.kind() == "pass_statement"))
}

fn imported(node: Node, text: &str, out: &mut Vec<Raw>) {
    let (start, end) = (node.start_byte(), node.end_byte());
    let mut cursor = node.walk();
    for name in node.children_by_field_name("name", &mut cursor) {
        let original = name.child_by_field_name("name").unwrap_or(name);
        out.push((
            text[original.byte_range()].to_string(),
            SymbolKind::Use,
            (start, end, end),
        ));
    }
}

#[cfg(test)]
mod tests {
    use lumen_core::text::char_slice;
    use lumen_core::types::Symbol;

    use super::super::python_symbols;
    use super::*;

    const SOURCE: &str = "from __future__ import annotations\nimport os.path\nfrom .model import Config, Tool as T\nfrom .rest import *\n\ntry:\n    from fast import loads\nexcept ImportError:\n    def loads(text):\n        return text\n\n\n@cache\ndef validate(config: Config) -> bool:\n    \"\"\"Checks the é config.\"\"\"\n    return bool(config.name)\n\n\nclass Check(Protocol):\n    \"\"\"A check.\"\"\"\n\n    def run(self) -> int: ...\n\n    @abc.abstractmethod\n    def stop(self):\n        \"\"\"Stops.\"\"\"\n\n    @abstractmethod\n    def clear(self):\n        pass\n\n    def load(self):\n        raise NotImplementedError(\"load\")\n\n    def close(self):\n        pass\n\n\nclass Local(Check):\n    async def run(self) -> int:\n        def inner():\n            return 1\n        return inner()\n\n\nclass Missing(Exception):\n    \"\"\"Nothing there.\"\"\"\n\n\ndef later(): ...\n";

    fn all(name: &str) -> Vec<Symbol> {
        python_symbols(SOURCE)
            .into_iter()
            .filter(|s| s.name == name)
            .collect()
    }

    fn kinds(name: &str) -> Vec<SymbolKind> {
        all(name).iter().map(|s| s.kind).collect()
    }

    #[test]
    fn a_function_starts_at_its_decorator_and_its_head_ends_after_the_docstring() {
        let [validate] = &all("validate")[..] else {
            panic!("one validate");
        };
        let head = char_slice(SOURCE, validate.start, validate.head_end);
        assert!(head.starts_with("@cache\ndef validate"), "{head}");
        assert!(head.ends_with("é config.\"\"\""), "{head}");
        assert_eq!(
            char_slice(SOURCE, validate.head_end, validate.end).trim(),
            "return bool(config.name)"
        );
    }

    #[test]
    fn a_head_without_a_docstring_ends_at_the_colon() {
        let run = &all("run")[1];
        assert!(char_slice(SOURCE, run.start, run.head_end).ends_with("-> int:"));
        let missing = &all("Missing")[0];
        assert!(char_slice(SOURCE, missing.start, missing.head_end).ends_with("(Exception):"));
    }

    #[test]
    fn methods_without_a_body_are_stubs_only_inside_a_class() {
        assert_eq!(kinds("run"), [SymbolKind::Stub, SymbolKind::Item]);
        for name in ["stop", "clear", "load"] {
            assert_eq!(kinds(name), [SymbolKind::Stub], "{name}");
        }
        for name in ["close", "later", "Check", "Local", "Missing"] {
            assert_eq!(kinds(name), [SymbolKind::Item], "{name}");
        }
        assert!(all("inner").is_empty());
    }

    #[test]
    fn imports_keep_the_name_they_have_in_their_module() {
        for name in ["Config", "Tool"] {
            assert_eq!(kinds(name), [SymbolKind::Use], "{name}");
        }
        assert_eq!(kinds("loads"), [SymbolKind::Use, SymbolKind::Item]);
        for name in ["T", "annotations", "path", "os", "*"] {
            assert!(all(name).is_empty(), "{name}");
        }
    }

    #[test]
    fn a_broken_file_keeps_the_functions_around_the_damage() {
        let source = "def before():\n    return 1\n\ndef (:\nx = = 2\n\ndef after():\n    return 2\n\nclass Open(\n";
        let names: Vec<_> = python_symbols(source).into_iter().map(|s| s.name).collect();
        for name in ["before", "after"] {
            assert!(names.iter().any(|n| n == name), "{name} of {names:?}");
        }
    }
}
