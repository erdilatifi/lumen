use tree_sitter::{Language, Node, Parser};

use crate::chunk::{Range, Tokens};

pub struct Unit {
    range: Range,
    path: Vec<String>,
    item: bool,
}

const CONTAINERS: &[&str] = &[
    "impl_item",
    "trait_item",
    "mod_item",
    "class_definition",
    "decorated_definition",
];
const MAX_DEPTH: usize = 64;

fn language(name: &str) -> Option<Language> {
    match name {
        "rust" => Some(tree_sitter_rust::LANGUAGE.into()),
        "python" => Some(tree_sitter_python::LANGUAGE.into()),
        _ => None,
    }
}

pub fn units(text: &str, lang: &str) -> Option<Vec<Unit>> {
    let mut parser = Parser::new();
    parser.set_language(&language(lang)?).ok()?;
    let tree = parser.parse(text, None)?;
    let mut out = Vec::new();
    collect(tree.root_node(), text, &[], (0, text.len()), &mut out);
    Some(out)
}

fn collect(node: Node, text: &str, path: &[String], bounds: Range, out: &mut Vec<Unit>) {
    let children: Vec<Node> = (0..node.child_count())
        .filter_map(|i| node.child(i))
        .collect();
    let mut cursor = bounds.0;
    for (i, child) in children.iter().enumerate() {
        let end = if i + 1 == children.len() {
            bounds.1
        } else {
            child.end_byte()
        };
        if end <= cursor {
            continue;
        }
        let name = label(*child, text);
        let item = name.is_some();
        let mut child_path = path.to_vec();
        child_path.extend(name);
        match body(*child) {
            Some(b) if CONTAINERS.contains(&child.kind()) && path.len() < MAX_DEPTH => {
                out.push(Unit {
                    range: (cursor, b.start_byte()),
                    path: child_path.clone(),
                    item,
                });
                collect(b, text, &child_path, (b.start_byte(), end), out);
            }
            _ => out.push(Unit {
                range: (cursor, end),
                path: child_path,
                item,
            }),
        }
        cursor = end;
    }
    if cursor < bounds.1 {
        out.push(Unit {
            range: (cursor, bounds.1),
            path: path.to_vec(),
            item: false,
        });
    }
}

fn body(node: Node) -> Option<Node> {
    if node.kind() == "decorated_definition" {
        return node.child_by_field_name("definition").and_then(body);
    }
    node.child_by_field_name("body")
}

fn label(node: Node, text: &str) -> Option<String> {
    let node = if node.kind() == "decorated_definition" {
        node.child_by_field_name("definition")?
    } else {
        node
    };
    let keyword = match node.kind() {
        "function_item" | "function_signature_item" => "fn",
        "impl_item" => "impl",
        "struct_item" => "struct",
        "enum_item" => "enum",
        "trait_item" => "trait",
        "mod_item" => "mod",
        "macro_definition" => "macro",
        "function_definition" => "def",
        "class_definition" => "class",
        _ => return None,
    };
    let name = node
        .child_by_field_name("name")
        .or_else(|| node.child_by_field_name("type"))?;
    Some(format!(
        "{keyword} {}",
        &text[name.start_byte()..name.end_byte()]
    ))
}

struct Open {
    range: Range,
    path: Vec<String>,
    item: bool,
}

pub fn group(
    text: &str,
    tokens: &Tokens,
    units: Vec<Unit>,
    max: usize,
) -> (Vec<Range>, Vec<Vec<String>>) {
    let mut ranges = Vec::new();
    let mut paths = Vec::new();
    let mut close = |open: Open| {
        let slice = &text[open.range.0..open.range.1];
        let start = open.range.0 + (slice.len() - slice.trim_start().len());
        let end = open.range.0 + slice.trim_end().len();
        if end > start {
            ranges.push((start, end));
            paths.push(open.path);
        }
    };
    let mut current: Option<Open> = None;
    for unit in units {
        let pieces = if tokens.count(unit.range) > max {
            line_windows(text, tokens, unit.range, max)
        } else {
            vec![unit.range]
        };
        for piece in pieces {
            current = match current.take() {
                Some(open)
                    if tokens.count((open.range.0, piece.1)) <= max
                        && !(unit.item && open.item) =>
                {
                    let (path, item) = if open.item {
                        (open.path, true)
                    } else {
                        (unit.path.clone(), unit.item)
                    };
                    Some(Open {
                        range: (open.range.0, piece.1),
                        path,
                        item,
                    })
                }
                Some(open) => {
                    close(open);
                    Some(Open {
                        range: piece,
                        path: unit.path.clone(),
                        item: unit.item,
                    })
                }
                None => Some(Open {
                    range: piece,
                    path: unit.path.clone(),
                    item: unit.item,
                }),
            };
        }
    }
    if let Some(open) = current {
        close(open);
    }
    (ranges, paths)
}

fn line_windows(text: &str, tokens: &Tokens, (s, e): Range, max: usize) -> Vec<Range> {
    let mut out = Vec::new();
    let mut start = s;
    let mut last = s;
    for (i, _) in text[s..e].match_indices('\n') {
        let line_end = s + i + 1;
        if tokens.count((start, line_end)) > max && last > start {
            out.push((start, last));
            start = last;
        }
        last = line_end;
    }
    out.push((start, e));
    out.into_iter()
        .flat_map(|r| {
            if tokens.count(r) > max {
                tokens.windows(r, max, 0)
            } else {
                vec![r]
            }
        })
        .collect()
}
