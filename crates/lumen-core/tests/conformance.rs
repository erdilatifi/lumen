use lumen_core::span::{Anchor, CONTEXT_CHARS, FUZZY_CONTEXT_CHARS, Reanchor, reanchor};
use lumen_core::text::{CharMap, char_slice, normalize};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("../../../conformance/vectors.json")).expect("vectors.json")
}

fn cases<'a>(v: &'a Value, section: &str) -> &'a Vec<Value> {
    v[section].as_array().expect(section)
}

fn text<'a>(case: &'a Value, key: &str) -> &'a str {
    case[key].as_str().expect(key)
}

fn num(case: &Value, key: &str) -> usize {
    case[key].as_u64().expect(key) as usize
}

fn pair(case: &Value, key: &str) -> (usize, usize) {
    let a = case[key].as_array().expect(key);
    (
        a[0].as_u64().unwrap() as usize,
        a[1].as_u64().unwrap() as usize,
    )
}

#[test]
fn context_sizes_match() {
    let v = vectors();
    assert_eq!(v["context_chars"], CONTEXT_CHARS);
    assert_eq!(v["fuzzy_context_chars"], FUZZY_CONTEXT_CHARS);
}

#[test]
fn normalize_vectors() {
    let v = vectors();
    for case in cases(&v, "normalize") {
        assert_eq!(
            normalize(text(case, "input")),
            text(case, "output"),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn slice_vectors() {
    let v = vectors();
    for case in cases(&v, "slice") {
        let doc = text(case, "text");
        let (start, end) = (num(case, "start"), num(case, "end"));
        let name = &case["name"];
        assert_eq!(
            char_slice(doc, start, end),
            text(case, "substring"),
            "{name}"
        );
        let map = CharMap::new(doc);
        let (b0, b1) = (map.to_byte(start), map.to_byte(end));
        assert_eq!((b0, b1), pair(case, "utf8"), "{name}");
        let utf16 = |b: usize| doc[..b].encode_utf16().count();
        assert_eq!((utf16(b0), utf16(b1)), pair(case, "utf16"), "{name}");
    }
}

#[test]
fn capture_vectors() {
    let v = vectors();
    for case in cases(&v, "capture") {
        let anchor = Anchor::capture(text(case, "text"), num(case, "start"), num(case, "end"));
        let name = &case["name"];
        assert_eq!(anchor.text, text(case, "quote"), "{name}");
        assert_eq!(anchor.prefix, text(case, "prefix"), "{name}");
        assert_eq!(anchor.suffix, text(case, "suffix"), "{name}");
    }
}

#[test]
fn reanchor_vectors() {
    let v = vectors();
    for case in cases(&v, "reanchor") {
        let anchor = Anchor::capture(text(case, "old"), num(case, "start"), num(case, "end"));
        let found = reanchor(text(case, "new"), &anchor);
        let expected = match text(case, "kind") {
            "stale" => Reanchor::Stale,
            kind => {
                let (start, end) = pair(case, "span");
                if kind == "exact" {
                    Reanchor::Exact { start, end }
                } else {
                    Reanchor::Fuzzy { start, end }
                }
            }
        };
        assert_eq!(found, expected, "{}", case["name"]);
    }
}
