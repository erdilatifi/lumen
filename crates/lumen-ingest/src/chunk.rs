use std::sync::Arc;

use lumen_core::config::{ChunkerConfig, ChunkerKind, PipelineConfig};
use lumen_core::text::{CharMap, sentence_ranges, token_ranges};
use lumen_core::traits::{Chunker, EmbedKind, Embedder, dot};
use lumen_core::types::{ChunkDraft, DocKind, SourceDoc};

use crate::code;
use crate::headings::{Heading, markdown_headings, path_at};

pub type Range = (usize, usize);

pub struct Tokens {
    starts: Vec<usize>,
    ends: Vec<usize>,
}

impl Tokens {
    pub fn new(text: &str) -> Self {
        let (starts, ends) = token_ranges(text).into_iter().unzip();
        Self { starts, ends }
    }

    pub fn count(&self, (s, e): Range) -> usize {
        let first = self.starts.partition_point(|&x| x < s);
        let last = self.starts.partition_point(|&x| x < e);
        last - first
    }

    pub fn windows(&self, (s, e): Range, size: usize, overlap: usize) -> Vec<Range> {
        let first = self.starts.partition_point(|&x| x < s);
        let last = self.starts.partition_point(|&x| x < e);
        if first == last {
            return vec![(s, e)];
        }
        let step = size.saturating_sub(overlap).max(1);
        let mut out = Vec::new();
        let mut i = first;
        loop {
            let j = (i + size).min(last);
            out.push((self.starts[i], self.ends[j - 1].min(e)));
            if j == last {
                break;
            }
            i += step;
        }
        out
    }

    pub fn back(&self, pos: usize, n: usize, floor: usize) -> usize {
        let idx = self.starts.partition_point(|&x| x < pos);
        let target = idx.saturating_sub(n);
        self.starts
            .get(target)
            .copied()
            .unwrap_or(pos)
            .max(floor)
            .min(pos)
    }
}

pub struct FixedChunker {
    pub(crate) max: usize,
    pub(crate) overlap: usize,
}

pub struct RecursiveChunker {
    pub(crate) max: usize,
    pub(crate) overlap: usize,
}

pub struct SemanticChunker {
    max: usize,
    threshold: f32,
    embedder: Arc<dyn Embedder>,
}

pub struct CodeChunker {
    pub(crate) fallback: RecursiveChunker,
}

pub fn build_chunker(config: &PipelineConfig, embedder: Arc<dyn Embedder>) -> Box<dyn Chunker> {
    let ChunkerConfig {
        kind,
        max_tokens,
        overlap_tokens,
        semantic_threshold,
        ..
    } = config.chunker;
    match kind {
        ChunkerKind::Fixed => Box::new(FixedChunker {
            max: max_tokens,
            overlap: overlap_tokens,
        }),
        ChunkerKind::Recursive => Box::new(RecursiveChunker {
            max: max_tokens,
            overlap: overlap_tokens,
        }),
        ChunkerKind::Semantic => Box::new(SemanticChunker {
            max: max_tokens,
            threshold: semantic_threshold,
            embedder,
        }),
        ChunkerKind::Code => Box::new(CodeChunker {
            fallback: RecursiveChunker {
                max: max_tokens,
                overlap: overlap_tokens,
            },
        }),
    }
}

impl Chunker for FixedChunker {
    fn signature(&self) -> String {
        format!("fixed-{}-{}", self.max, self.overlap)
    }

    fn chunk(&self, doc: &SourceDoc) -> Vec<ChunkDraft> {
        let tokens = Tokens::new(&doc.text);
        let ranges = tokens.windows((0, doc.text.len()), self.max, self.overlap);
        finish(doc, ranges, &headings_for(doc), None)
    }
}

impl Chunker for RecursiveChunker {
    fn signature(&self) -> String {
        format!("recursive-{}-{}", self.max, self.overlap)
    }

    fn chunk(&self, doc: &SourceDoc) -> Vec<ChunkDraft> {
        finish(
            doc,
            self.ranges(&doc.text, &doc.kind),
            &headings_for(doc),
            None,
        )
    }
}

impl RecursiveChunker {
    pub fn ranges(&self, text: &str, kind: &DocKind) -> Vec<Range> {
        let tokens = Tokens::new(text);
        let budget = self.max.saturating_sub(self.overlap).max(8);
        let headings = if matches!(kind, DocKind::Markdown | DocKind::Html) {
            markdown_headings(text)
        } else {
            vec![]
        };
        let ctx = Split {
            text,
            tokens: &tokens,
            max: budget,
            headings: &headings,
        };
        let ranges = trim_all(text, ctx.split((0, text.len()), 0));
        with_overlap(&tokens, ranges, self.overlap)
    }
}

struct Split<'a> {
    text: &'a str,
    tokens: &'a Tokens,
    max: usize,
    headings: &'a [Heading],
}

const LEVELS: usize = 4;

impl Split<'_> {
    fn split(&self, range: Range, level: usize) -> Vec<Range> {
        if self.tokens.count(range) <= self.max {
            return vec![range];
        }
        if level >= LEVELS {
            return self.tokens.windows(range, self.max, 0);
        }
        let cuts = self.cuts(range, level);
        if cuts.is_empty() {
            return self.split(range, level + 1);
        }
        let mut bounds = vec![range.0];
        bounds.extend(cuts);
        bounds.push(range.1);
        let mut out: Vec<Range> = Vec::new();
        let mut current: Option<Range> = None;
        for w in bounds.windows(2) {
            let piece = (w[0], w[1]);
            let parts = if self.tokens.count(piece) > self.max {
                self.split(piece, level + 1)
            } else {
                vec![piece]
            };
            for part in parts {
                current = match current {
                    Some((s, _)) if self.tokens.count((s, part.1)) <= self.max => Some((s, part.1)),
                    Some(done) => {
                        out.push(done);
                        Some(part)
                    }
                    None => Some(part),
                };
            }
        }
        out.extend(current);
        out
    }

    fn cuts(&self, (s, e): Range, level: usize) -> Vec<usize> {
        let inside = |p: &usize| *p > s && *p < e;
        match level {
            0 => self.headings.iter().map(|h| h.pos).filter(inside).collect(),
            1 => self.text[s..e]
                .match_indices("\n\n")
                .map(|(i, _)| s + i + 2)
                .filter(inside)
                .collect(),
            2 => self.text[s..e]
                .match_indices('\n')
                .map(|(i, _)| s + i + 1)
                .filter(inside)
                .collect(),
            _ => sentence_ranges(&self.text[s..e])
                .into_iter()
                .map(|(a, _)| s + a)
                .filter(inside)
                .collect(),
        }
    }
}

fn trim_all(text: &str, ranges: Vec<Range>) -> Vec<Range> {
    ranges
        .into_iter()
        .filter_map(|(s, e)| {
            let slice = &text[s..e];
            let start = s + (slice.len() - slice.trim_start().len());
            let end = s + slice.trim_end().len();
            (end > start).then_some((start, end))
        })
        .collect()
}

fn with_overlap(tokens: &Tokens, ranges: Vec<Range>, overlap: usize) -> Vec<Range> {
    if overlap == 0 {
        return ranges;
    }
    let mut out = Vec::with_capacity(ranges.len());
    for (i, &(s, e)) in ranges.iter().enumerate() {
        let start = if i == 0 {
            s
        } else {
            tokens.back(s, overlap, ranges[i - 1].0)
        };
        out.push((start, e));
    }
    out
}

impl Chunker for SemanticChunker {
    fn signature(&self) -> String {
        format!(
            "semantic-{}-{}-{}",
            self.max,
            self.threshold,
            self.embedder.id()
        )
    }

    fn chunk(&self, doc: &SourceDoc) -> Vec<ChunkDraft> {
        let text = &doc.text;
        let sentences = sentence_ranges(text);
        if sentences.is_empty() {
            return vec![];
        }
        let inputs: Vec<String> = sentences
            .iter()
            .map(|&(s, e)| text[s..e].to_string())
            .collect();
        let vectors = self
            .embedder
            .embed(&inputs, EmbedKind::Passage)
            .unwrap_or_default();
        let tokens = Tokens::new(text);
        let mut ranges: Vec<Range> = Vec::new();
        let mut start = sentences[0].0;
        for i in 1..sentences.len() {
            let candidate = (start, sentences[i].1);
            let similar = vectors
                .get(i)
                .zip(vectors.get(i - 1))
                .is_none_or(|(a, b)| dot(a, b) >= self.threshold);
            if !similar || tokens.count(candidate) > self.max {
                ranges.push((start, sentences[i - 1].1));
                start = sentences[i].0;
            }
        }
        ranges.push((start, sentences[sentences.len() - 1].1));
        let ranges = ranges
            .into_iter()
            .flat_map(|r| {
                if tokens.count(r) > self.max {
                    tokens.windows(r, self.max, 0)
                } else {
                    vec![r]
                }
            })
            .collect();
        finish(doc, ranges, &headings_for(doc), None)
    }
}

impl Chunker for CodeChunker {
    fn signature(&self) -> String {
        format!("code-{}-{}", self.fallback.max, self.fallback.overlap)
    }

    fn chunk(&self, doc: &SourceDoc) -> Vec<ChunkDraft> {
        let language = doc.language.as_deref().unwrap_or_default();
        if doc.kind != DocKind::Code {
            return self.fallback.chunk(doc);
        }
        match code::units(&doc.text, language) {
            Some(units) => {
                let tokens = Tokens::new(&doc.text);
                let (ranges, paths) = code::group(&doc.text, &tokens, units, self.fallback.max);
                finish(doc, ranges, &[], Some(paths))
            }
            None => self.fallback.chunk(doc),
        }
    }
}

fn headings_for(doc: &SourceDoc) -> Vec<Heading> {
    match doc.kind {
        DocKind::Markdown | DocKind::Html => markdown_headings(&doc.text),
        _ => vec![],
    }
}

fn finish(
    doc: &SourceDoc,
    ranges: Vec<Range>,
    headings: &[Heading],
    paths: Option<Vec<Vec<String>>>,
) -> Vec<ChunkDraft> {
    let map = CharMap::new(&doc.text);
    ranges
        .into_iter()
        .enumerate()
        .filter(|(_, (s, e))| !doc.text[*s..*e].trim().is_empty())
        .map(|(i, (s, e))| ChunkDraft {
            start: map.to_char(s),
            end: map.to_char(e),
            heading_path: match &paths {
                Some(p) => p[i].clone(),
                None => path_at(headings, s),
            },
            text: doc.text[s..e].to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::text::token_count;
    use proptest::prelude::*;

    fn doc(text: &str, kind: DocKind, language: Option<&str>) -> SourceDoc {
        SourceDoc {
            uri: "t".into(),
            title: "t".into(),
            kind,
            language: language.map(String::from),
            text: text.into(),
        }
    }

    fn check(chunks: &[ChunkDraft], d: &SourceDoc, max: usize) {
        let map = CharMap::new(&d.text);
        for c in chunks {
            assert_eq!(c.text, &d.text[map.to_byte(c.start)..map.to_byte(c.end)]);
            assert!(
                token_count(&c.text) <= max,
                "chunk over limit: {}",
                token_count(&c.text)
            );
        }
        let mut covered = vec![false; d.text.len()];
        for c in chunks {
            covered[map.to_byte(c.start)..map.to_byte(c.end)]
                .iter_mut()
                .for_each(|b| *b = true);
        }
        for (i, ch) in d.text.char_indices() {
            assert!(ch.is_whitespace() || covered[i], "lost char {ch:?} at {i}");
        }
    }

    const MD: &str = "# Title\n\nIntro paragraph with some words. Another sentence here.\n\n## Section One\n\nBody text for section one goes here and continues for a while with many words to fill space.\n\n```rust\nfn main() {\n    println!(\"hi\");\n}\n```\n\n## Section Two\n\nShort.";

    #[test]
    fn recursive_tracks_headings() {
        let d = doc(MD, DocKind::Markdown, None);
        let chunks = RecursiveChunker {
            max: 24,
            overlap: 0,
        }
        .chunk(&d);
        check(&chunks, &d, 24);
        assert!(
            chunks
                .iter()
                .any(|c| c.heading_path == ["Title", "Section Two"])
        );
    }

    #[test]
    fn code_chunker_splits_on_items() {
        let src = "use std::io;\n\nfn alpha() -> u32 {\n    1\n}\n\nstruct Beta {\n    x: u32,\n}\n\nimpl Beta {\n    fn gamma(&self) -> u32 {\n        self.x + 1\n    }\n\n    fn delta(&self) -> u32 {\n        self.x + 2\n    }\n}\n";
        let d = doc(src, DocKind::Code, Some("rust"));
        let chunks = CodeChunker {
            fallback: RecursiveChunker {
                max: 20,
                overlap: 0,
            },
        }
        .chunk(&d);
        check(&chunks, &d, 20);
        assert!(
            chunks
                .iter()
                .any(|c| c.heading_path.iter().any(|p| p == "fn alpha"))
        );
        assert!(
            chunks
                .iter()
                .any(|c| c.heading_path == ["impl Beta", "fn delta"])
        );
    }

    #[test]
    fn python_code_is_parsed() {
        let src = "import os\n\nclass A:\n    def f(self):\n        return 1\n\n    def g(self):\n        return 2\n\ndef h():\n    return os.getcwd()\n";
        let d = doc(src, DocKind::Code, Some("python"));
        let chunks = CodeChunker {
            fallback: RecursiveChunker {
                max: 12,
                overlap: 0,
            },
        }
        .chunk(&d);
        check(&chunks, &d, 12);
        assert!(
            chunks
                .iter()
                .any(|c| c.heading_path == ["class A", "def g"])
        );
    }

    fn prose() -> impl Strategy<Value = String> {
        proptest::collection::vec(
            prop_oneof![
                "[a-zé]{1,9}".prop_map(|w| format!("{w} ")),
                Just(". ".to_string()),
                Just("\n".to_string()),
                Just("\n\n## Head\n\n".to_string()),
                Just("✓ ".to_string()),
            ],
            0..300,
        )
        .prop_map(|v| v.concat())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn fixed_keeps_text_and_limit(text in prose(), max in 16usize..80, overlap in 0usize..8) {
            let d = doc(&text, DocKind::Text, None);
            check(&FixedChunker { max, overlap }.chunk(&d), &d, max);
        }

        #[test]
        fn recursive_keeps_text_and_limit(text in prose(), max in 16usize..80, overlap in 0usize..8) {
            let d = doc(&text, DocKind::Markdown, None);
            check(&RecursiveChunker { max, overlap }.chunk(&d), &d, max);
        }
    }
}
