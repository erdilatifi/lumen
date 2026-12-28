use std::sync::Arc;

use lumen_core::config::{ChunkerKind, PipelineConfig};
use lumen_core::text::CharMap;
use lumen_core::traits::{EmbedKind, Embedder};
use lumen_core::types::SourceDoc;
use lumen_ingest::symbols::document_symbols;
use lumen_ingest::{build_chunker, uploaded};
use proptest::prelude::*;

struct Lengths;

impl Embedder for Lengths {
    fn id(&self) -> &str {
        "lengths"
    }

    fn dim(&self) -> usize {
        2
    }

    fn embed(&self, texts: &[String], _kind: EmbedKind) -> lumen_core::Result<Vec<Vec<f32>>> {
        Ok(texts.iter().map(|t| vec![1.0, t.len() as f32]).collect())
    }
}

const NAMES: &[&str] = &[
    "a.txt", "a.md", "a.html", "a.pdf", "a.docx", "a.rs", "a.py", "a",
];

const PIECES: &[&str] = &[
    "word ", "é", "漢字", "🦀", " ", "\n", "\n\n", "\r\n", ".", "? ", "# ", "## ", "```", "---",
    "|", "- ", "<", ">", "</", "<div>", "</div>", "<table>", "<tr>", "<td>", "<pre>", "&", "&amp;",
    "&#", ";", "{", "}", "(", ")", "\"", "'", "fn ", "mod ", "impl ", "use ", "::", "struct ",
    "def ", "class ", "    ", "\t", "//", "/*", "*/", "\u{0}", "\u{feff}",
];

fn soup() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(PIECES), 0..300).prop_map(|p| p.concat())
}

fn chunks_point_into_the_text(doc: &SourceDoc, max_tokens: usize, overlap: usize) {
    let map = CharMap::new(&doc.text);
    for kind in [
        ChunkerKind::Fixed,
        ChunkerKind::Recursive,
        ChunkerKind::Semantic,
        ChunkerKind::Code,
    ] {
        let mut config = PipelineConfig::default();
        config.chunker.kind = kind;
        config.chunker.max_tokens = max_tokens;
        config.chunker.overlap_tokens = overlap;
        for chunk in build_chunker(&config, Arc::new(Lengths)).chunk(doc) {
            let span = map.to_byte(chunk.start)..map.to_byte(chunk.end);
            assert_eq!(
                doc.text.get(span),
                Some(chunk.text.as_str()),
                "{kind:?} {}..{}",
                chunk.start,
                chunk.end
            );
        }
    }
}

fn pdf(body: &str) -> Vec<u8> {
    let stream = "BT /F1 12 Tf 72 700 Td (needle) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> {body} >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for offset in offsets {
        out.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
            objects.len() + 1
        )
        .bytes(),
    );
    out
}

#[test]
fn chunk_offsets_count_characters_in_multibyte_text() {
    for text in ["use ? \n\n漢字</div>}", "use ? 漢字}", "'&- 🦀(mod >\n```"] {
        let doc = uploaded("a.txt", text.as_bytes()).unwrap().unwrap();
        chunks_point_into_the_text(&doc, 16, 0);
        let chunks = build_chunker(&PipelineConfig::default(), Arc::new(Lengths)).chunk(&doc);
        assert_eq!(chunks.len(), 1);
        assert_eq!(
            (chunks[0].start, chunks[0].end),
            (0, doc.text.chars().count())
        );
    }
}

fn symbols_point_into_the_text(doc: &SourceDoc) {
    let len = doc.text.chars().count();
    for s in document_symbols(doc).unwrap_or_default() {
        assert!(!s.name.is_empty(), "{s:?}");
        assert!(
            s.start <= s.head_end && s.head_end <= s.end && s.end <= len,
            "{s:?} of {len}"
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn any_bytes_under_any_name_are_read_or_refused(
        name in prop::sample::select(NAMES),
        bytes in prop::collection::vec(any::<u8>(), 0..2000),
    ) {
        let _ = uploaded(name, &bytes);
    }

    #[test]
    fn every_chunk_of_any_document_points_into_its_text(
        name in prop::sample::select(NAMES),
        text in prop_oneof![soup(), ".{0,1500}"],
        max_tokens in 16usize..80,
        overlap in 0usize..16,
    ) {
        if let Ok(Some(doc)) = uploaded(name, text.as_bytes()) {
            chunks_point_into_the_text(&doc, max_tokens, overlap);
            symbols_point_into_the_text(&doc);
        }
    }

    #[test]
    fn a_damaged_pdf_is_read_or_refused(
        damage in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..12),
        keep in any::<prop::sample::Index>(),
    ) {
        let mut bytes = pdf("");
        for (at, byte) in damage {
            let at = at.index(bytes.len());
            bytes[at] = byte;
        }
        let _ = uploaded("a.pdf", &bytes);
        bytes.truncate(keep.index(bytes.len()));
        let _ = uploaded("a.pdf", &bytes);
    }
}

#[test]
fn a_deeply_nested_pdf_is_read_without_exhausting_the_stack() {
    let sound = uploaded("a.pdf", &pdf("")).unwrap().unwrap();
    assert_eq!(sound.text.trim(), "needle");
    for (open, close) in [("[", "]"), ("<< /K ", " >>")] {
        let nested = format!("/Deep {}{}", open.repeat(100_000), close.repeat(100_000));
        let _ = uploaded("a.pdf", &pdf(&nested));
    }
}
