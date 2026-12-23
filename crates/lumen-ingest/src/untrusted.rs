use lumen_core::text::CharMap;
use lumen_core::traits::Chunker;
use lumen_core::types::SourceDoc;
use proptest::prelude::*;

use crate::chunk::{CodeChunker, FixedChunker, RecursiveChunker};
use crate::load::uploaded;
use crate::symbols::document_symbols;
use crate::{docx, pdf};

const NAMES: &[&str] = &[
    "notes.md",
    "page.html",
    "plain.txt",
    "lib.rs",
    "app.py",
    "main.ts",
    "cfg.toml",
    "report.docx",
    "paper.pdf",
    "../../etc/passwd.md",
    "a/./b\\..\\c.HTML",
    "no-extension",
    "",
];

const FRAGMENTS: &[&str] = &[
    "# Title\n",
    "## Sub\n\n",
    "<p>",
    "</p>",
    "<script>x()</script>",
    "<!--",
    "-->",
    "&amp;",
    "&#x1F600;",
    "&",
    "fn main() {",
    "}",
    "impl X for Y {",
    "pub struct S;",
    "def f():\n    pass\n",
    "\r\n",
    "\t",
    "\u{feff}",
    "\u{200b}",
    "é",
    "日本語",
    "🦀",
    "```rust\n",
    "```\n",
    "word ",
    "\u{0}",
];

fn texty() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(prop::sample::select(FRAGMENTS), 0..120)
        .prop_map(|parts| parts.concat().into_bytes())
}

fn mutated(base: Vec<u8>) -> impl Strategy<Value = Vec<u8>> {
    let len = base.len();
    (prop::collection::vec((0..len, any::<u8>()), 0..8), 0..=len).prop_map(move |(flips, keep)| {
        let mut bytes = base.clone();
        for (at, value) in flips {
            bytes[at] = value;
        }
        bytes.truncate(keep.max(1));
        bytes
    })
}

fn payload() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        prop::collection::vec(any::<u8>(), 0..512),
        texty(),
        mutated(docx::sample(
            r#"<w:document><w:body><w:p><w:r><w:t>Hello &amp; world</w:t></w:r></w:p></w:body></w:document>"#,
            None,
        )),
        mutated(pdf::sample(&["first line", "second line"])),
    ]
}

fn assert_in_bounds(doc: &SourceDoc, chunker: &dyn Chunker) {
    let map = CharMap::new(&doc.text);
    let len = map.char_len();
    for c in chunker.chunk(doc) {
        assert!(
            c.start <= c.end && c.end <= len,
            "{}..{} of {len}",
            c.start,
            c.end
        );
        assert_eq!(c.text, doc.text[map.to_byte(c.start)..map.to_byte(c.end)]);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn uploads_never_panic_and_chunks_stay_in_bounds(
        name in prop::sample::select(NAMES),
        bytes in payload(),
        max in 8usize..64,
    ) {
        let Ok(Some(doc)) = uploaded(name, &bytes) else {
            return Ok(());
        };
        prop_assert!(doc.uri.starts_with("upload/"));
        prop_assert!(!doc.uri.contains(".."));
        assert_in_bounds(&doc, &FixedChunker { max, overlap: max / 4 });
        assert_in_bounds(&doc, &RecursiveChunker { max, overlap: max / 4 });
        assert_in_bounds(&doc, &CodeChunker { fallback: RecursiveChunker { max, overlap: 0 } });
        let len = doc.text.chars().count();
        for s in document_symbols(&doc).unwrap_or_default() {
            prop_assert!(s.start <= s.head_end && s.head_end <= s.end && s.end <= len);
        }
    }
}
