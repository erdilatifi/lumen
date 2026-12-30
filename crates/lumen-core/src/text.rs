use regex::Regex;
use std::sync::LazyLock;
use unicode_segmentation::UnicodeSegmentation;

static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\w+|[^\w\s]").expect("token regex"));
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_]+").expect("word regex"));
static TERM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\p{L}\p{N}_]+(?:(?:::|\.)[\p{L}\p{N}_]+)*").expect("term regex")
});
static ASK_BREAK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\?\s+|;\s+|,?\s+and\s+").expect("ask break regex"));

const ASK_WORDS: &[&str] = &[
    "what", "how", "which", "where", "when", "why", "who", "whose", "whom", "does", "do", "did",
    "is", "are", "was", "can", "could", "should", "would",
];

pub fn normalize(raw: &str) -> String {
    crate::injection::strip_invisible(&raw.replace("\r\n", "\n"))
}

pub fn token_count(text: &str) -> usize {
    TOKEN.find_iter(text).count()
}

pub fn token_ranges(text: &str) -> Vec<(usize, usize)> {
    TOKEN
        .find_iter(text)
        .map(|m| (m.start(), m.end()))
        .collect()
}

pub fn written_words(text: &str) -> impl Iterator<Item = &str> {
    WORD.find_iter(text).map(|m| m.as_str())
}

pub fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    written_words(text).map(str::to_lowercase)
}

pub fn is_content_word(word: &str) -> bool {
    word.chars().count() > 2 && !STOPWORDS.contains(&word)
}

pub fn content_words(text: &str) -> Vec<String> {
    words(text).filter(|w| is_content_word(w)).collect()
}

const MAX_CODE_SPAN_SENTENCE: usize = 600;

pub fn sentence_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut open = None;
    for (start, sentence) in text.split_sentence_bound_indices() {
        let begin = *open.get_or_insert(start);
        let end = start + sentence.len();
        let joined = &text[begin..end];
        let inside_code = joined.replace("```", "").matches('`').count() % 2 == 1
            && joined.len() < MAX_CODE_SPAN_SENTENCE
            && !joined.contains("\n\n");
        if !inside_code {
            open = None;
            push_trimmed(&mut out, text, begin, end);
        }
    }
    if let Some(begin) = open {
        push_trimmed(&mut out, text, begin, text.len());
    }
    out
}

fn push_trimmed(out: &mut Vec<(usize, usize)>, text: &str, start: usize, end: usize) {
    let slice = &text[start..end];
    let trimmed_start = start + (slice.len() - slice.trim_start().len());
    let trimmed_end = start + slice.trim_end().len();
    if trimmed_end > trimmed_start {
        out.push((trimmed_start, trimmed_end));
    }
}

fn starts_block(line: &str) -> bool {
    let line = line.trim_start();
    line.is_empty()
        || line.starts_with(['#', '>', '|', '<'])
        || is_marker(line)
        || is_fence(line)
        || is_label(line)
        || line
            .split_once(". ")
            .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

fn is_marker(line: &str) -> bool {
    let mut chars = line.chars();
    let bullet = chars.next().is_some_and(|c| "-*+".contains(c))
        && chars.next().is_none_or(char::is_whitespace);
    bullet || is_rule(line)
}

fn is_rule(line: &str) -> bool {
    let marks: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    marks.len() >= 3 && marks.iter().all(|&c| c == marks[0] && "-*_".contains(c))
}

fn is_label(line: &str) -> bool {
    let line = line.trim();
    line.ends_with(']') && line.contains('[') && !line.contains(char::is_whitespace)
}

fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

fn code_lines(lines: &[&str]) -> Vec<bool> {
    let fences: Vec<&str> = lines.iter().copied().filter(|l| is_fence(l)).collect();
    let mut inside = fences.len() % 2 == 1 && fences.first().is_some_and(|f| f.trim().len() == 3);
    lines
        .iter()
        .map(|line| {
            let fence = is_fence(line);
            let code = inside || fence;
            if fence {
                inside = !inside;
            }
            code
        })
        .collect()
}

pub fn code_block_ranges(text: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut offset = 0;
    for (line, code) in lines.iter().zip(code_lines(&lines)) {
        let end = offset + line.len();
        if code {
            match out.last_mut() {
                Some(last) if last.1 + 1 == offset => last.1 = end,
                _ => out.push((offset, end)),
            }
        }
        offset = end + 1;
    }
    out
}

fn comment_marker(line: &str) -> Option<usize> {
    let body = line.trim_start();
    let marker = ["///", "//!", "//"]
        .into_iter()
        .find(|m| body.starts_with(m))?;
    Some(line.len() - body.len() + marker.len())
}

const DOCSTRING_QUOTES: [&str; 2] = ["\"\"\"", "'''"];

fn closing_quote(line: &str, quote: &str) -> Option<usize> {
    let end = line.trim_end();
    end.ends_with(quote)
        .then(|| line.len() - end.len() + quote.len())
}

fn comment_spans(text: &str) -> Vec<Option<(usize, usize)>> {
    let mut open: Option<&str> = None;
    text.split('\n')
        .map(|line| {
            if let Some(quote) = open {
                let close = closing_quote(line, quote);
                if close.is_some() {
                    open = None;
                }
                return Some((0, close.unwrap_or(0)));
            }
            if let Some(n) = comment_marker(line) {
                return Some((n, 0));
            }
            let body = line.trim_start();
            let quote = DOCSTRING_QUOTES.into_iter().find(|q| body.starts_with(q))?;
            let n = line.len() - body.len() + quote.len();
            match closing_quote(&line[n..], quote) {
                Some(close) => Some((n, close)),
                None => {
                    open = Some(quote);
                    Some((n, 0))
                }
            }
        })
        .collect()
}

pub fn prose_text(text: &str) -> String {
    text.split('\n')
        .zip(comment_spans(text))
        .map(|(line, span)| match span {
            Some((head, tail)) if head + tail <= line.len() => format!(
                "{}{}{}",
                " ".repeat(head),
                &line[head..line.len() - tail],
                " ".repeat(tail)
            ),
            _ => line.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn prose_sentence_ranges(text: &str) -> Vec<(usize, usize)> {
    let comment: Vec<bool> = comment_spans(text).iter().map(Option::is_some).collect();
    let prose = prose_text(text);
    let lines: Vec<&str> = prose.split('\n').collect();
    let code = code_lines(&lines);
    let mut joined = String::with_capacity(text.len());
    for (i, line) in lines.iter().enumerate() {
        joined.push_str(line);
        if let Some(next) = lines.get(i + 1) {
            let wrapped = !code[i]
                && !code[i + 1]
                && comment[i] == comment[i + 1]
                && !starts_block(line)
                && !starts_block(next);
            joined.push(if wrapped { ' ' } else { '\n' });
        }
    }
    sentence_ranges(&joined)
}

pub fn paragraph_range(text: &str, start: usize, end: usize) -> (usize, usize) {
    let mut lines = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        lines.push((at, line));
        at += line.len();
    }
    let blank = |i: usize| lines[i].1.trim().is_empty();
    let line_of = |byte: usize| lines.partition_point(|(from, _)| *from <= byte) - 1;
    let block_start = |mut i: usize| {
        while i > 0 && !blank(i - 1) {
            i -= 1;
        }
        i
    };
    let mut first = block_start(line_of(start));
    let mut last = line_of(end - 1);
    while last + 1 < lines.len() && !blank(last + 1) {
        last += 1;
    }
    while belongs_to_list(lines[first].1) {
        let Some(above) = (0..first).rev().find(|&i| !blank(i)) else {
            break;
        };
        first = block_start(above);
    }
    let from = lines[first].0;
    let to = lines[last].0 + lines[last].1.trim_end().len();
    (from.min(start), to.max(end))
}

fn belongs_to_list(line: &str) -> bool {
    let numbered = line
        .trim_start()
        .split_once(['.', ')'])
        .is_some_and(|(n, rest)| {
            !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && rest.starts_with(' ')
        });
    line.starts_with([' ', '\t'])
        || numbered
        || (is_marker(line.trim_start()) && !is_rule(line.trim_start()))
}

pub struct CharMap {
    byte_to_char: Vec<u32>,
    char_to_byte: Vec<u32>,
}

impl CharMap {
    pub fn new(text: &str) -> Self {
        let mut byte_to_char = vec![0u32; text.len() + 1];
        let mut char_to_byte = Vec::with_capacity(text.len() + 1);
        let mut chars = 0u32;
        for (byte, ch) in text.char_indices() {
            char_to_byte.push(byte as u32);
            byte_to_char[byte..byte + ch.len_utf8()].fill(chars);
            chars += 1;
        }
        byte_to_char[text.len()] = chars;
        char_to_byte.push(text.len() as u32);
        Self {
            byte_to_char,
            char_to_byte,
        }
    }

    pub fn to_char(&self, byte: usize) -> usize {
        self.byte_to_char[byte.min(self.byte_to_char.len() - 1)] as usize
    }

    pub fn to_byte(&self, ch: usize) -> usize {
        self.char_to_byte[ch.min(self.char_to_byte.len() - 1)] as usize
    }

    pub fn char_len(&self) -> usize {
        self.char_to_byte.len() - 1
    }
}

pub fn char_slice(text: &str, start: usize, end: usize) -> &str {
    let map = CharMap::new(text);
    &text[map.to_byte(start)..map.to_byte(end)]
}

pub fn lexical_overlap(claim: &str, evidence: &str) -> f32 {
    let claim_words = content_words(claim);
    if claim_words.is_empty() {
        return 0.0;
    }
    let evidence_words: std::collections::HashSet<String> =
        content_words(evidence).into_iter().collect();
    let hits = claim_words
        .iter()
        .filter(|w| evidence_words.contains(*w))
        .count();
    hits as f32 / claim_words.len() as f32
}

fn opens_ask(rest: &str) -> bool {
    let mut next = words(rest).take(2);
    let is_ask = |w: Option<String>| w.is_some_and(|w| ASK_WORDS.contains(&w.as_str()));
    is_ask(next.next()) || is_ask(next.next())
}

pub fn question_parts(question: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0;
    for m in ASK_BREAK.find_iter(question) {
        let joined_by_and = m
            .as_str()
            .trim()
            .trim_start_matches(',')
            .trim()
            .eq_ignore_ascii_case("and");
        if joined_by_and && !opens_ask(&question[m.end()..]) {
            continue;
        }
        parts.push(&question[start..m.start()]);
        start = m.end();
    }
    parts.push(&question[start..]);
    let parts: Vec<String> = parts
        .into_iter()
        .map(|p| {
            p.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '?'))
                .to_string()
        })
        .filter(|p| content_words(p).len() >= 2)
        .collect();
    if parts.len() > 1 { parts } else { Vec::new() }
}

fn is_specific(term: &str) -> bool {
    let core = term.trim_matches('_');
    let starts_with_letter = core.chars().next().is_some_and(char::is_alphabetic);
    let has_digit = core.chars().any(|c| c.is_ascii_digit());
    let camel = core
        .chars()
        .zip(core.chars().skip(1))
        .any(|(a, b)| a.is_lowercase() && b.is_uppercase());
    let segments: Vec<&str> = core.split(['.', ':']).filter(|s| !s.is_empty()).collect();
    let path =
        segments.len() > 1 && starts_with_letter && segments.iter().all(|s| s.chars().count() >= 2);
    starts_with_letter
        && (core.contains("::")
            || path
            || core.contains('_')
            || camel
            || (has_digit && core.chars().count() >= 3))
}

fn is_name(term: &str, before: &str) -> bool {
    let opens_sentence = before
        .trim_end_matches(|c: char| c.is_whitespace() || "\"'`(".contains(c))
        .chars()
        .last()
        .is_none_or(|c| ".?!:".contains(c));
    !opens_sentence
        && term.chars().next().is_some_and(char::is_uppercase)
        && term.chars().count() >= 3
        && term.chars().all(char::is_alphabetic)
}

pub fn specific_terms(query: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    for m in TERM.find_iter(query) {
        let term = m.as_str().trim_matches(|c| c == '.' || c == ':');
        let named = is_specific(term) || is_name(term, &query[..m.start()]);
        if named && !terms.iter().any(|t| t.eq_ignore_ascii_case(term)) {
            terms.push(term.to_string());
        }
    }
    terms
}

pub fn mentions(lowercase_text: &str, term: &str) -> bool {
    let distinct_last = term.rsplit([':', '.']).next().is_some_and(is_specific);
    let term = term.to_lowercase();
    let singular = term
        .strip_suffix("es")
        .or_else(|| term.strip_suffix('s'))
        .filter(|s| s.chars().count() >= 3);
    if lowercase_text.contains(&term) || singular.is_some_and(|s| lowercase_text.contains(s)) {
        return true;
    }
    let segments: Vec<&str> = term
        .split(['.', ':'])
        .filter(|s| s.chars().count() >= 2)
        .collect();
    let Some(last) = segments.last() else {
        return false;
    };
    segments.len() > 1
        && segments.iter().all(|s| lowercase_text.contains(s))
        && (distinct_last
            || lowercase_text.contains(&format!("::{last}"))
            || lowercase_text.contains(&format!(".{last}")))
}

const STOPWORDS: &[&str] = &[
    "the", "and", "for", "are", "but", "not", "you", "all", "any", "can", "had", "her", "was",
    "one", "our", "out", "has", "have", "this", "that", "with", "they", "from", "what", "when",
    "which", "will", "would", "there", "their", "been", "were", "than", "then", "them", "these",
    "those", "into", "also", "only", "such", "some", "each", "other", "more", "most", "very",
    "just", "about", "over", "your", "does", "how", "why", "who", "use", "used", "using", "its",
    "may", "must", "should", "could", "where", "here", "able", "being", "both", "same",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_widens_to_its_paragraph_and_the_line_that_introduces_a_list() {
        for (text, chosen, whole) in [
            (
                "Intro.\n\nThe warranty does not cover water damage.\n\nEnd.",
                "cover water",
                "The warranty does not cover water damage.",
            ),
            (
                "Intro.\n\nNot covered:\n\n- fire\n\n- water damage\n",
                "water damage",
                "Not covered:\n\n- fire\n\n- water damage",
            ),
            (
                "# Exclusions\n\n1) fire\n2) water\n   in any form\n",
                "any form",
                "# Exclusions\n\n1) fire\n2) water\n   in any form",
            ),
        ] {
            let start = text.find(chosen).unwrap();
            let (from, to) = paragraph_range(text, start, start + chosen.len());
            assert_eq!(&text[from..to], whole, "{chosen}");
        }
    }

    #[test]
    fn finds_names_the_documents_must_mention() {
        assert_eq!(
            specific_terms("How do I connect to PostgreSQL with psycopg2?"),
            ["PostgreSQL", "psycopg2"]
        );
        assert_eq!(
            specific_terms("What does `std::fs::read_to_string` return, and is os.path.join safe?"),
            ["std::fs::read_to_string", "os.path.join"]
        );
        assert_eq!(
            specific_terms("Is HashMap faster than a Vec in Rust 2021?"),
            ["HashMap", "Vec", "Rust"]
        );
        assert_eq!(
            specific_terms("What changed in Python 3.13, e.g. for 10x speed?"),
            ["Python"]
        );
        assert_eq!(
            specific_terms("Kotlin aside, how does Go's \"Terraform\" lock state?"),
            ["Terraform"]
        );
        assert!(specific_terms("How do I read a file line by line? Then what?").is_empty());
    }

    #[test]
    fn mentions_accepts_plurals_and_split_paths() {
        let text = "use std::fs; then call fs::read_to_string. hashmaps store pairs.";
        assert!(mentions(text, "std::fs::read_to_string"));
        assert!(mentions(text, "HashMap"));
        assert!(mentions(text, "HashMaps"));
        assert!(!mentions(text, "psycopg2"));
        assert!(!mentions(text, "tokio::spawn"));
        assert!(!mentions(
            "each variant of an enum in std is listed",
            "std::variant"
        ));
        assert!(mentions(
            "pub enum state { publiclyaccessiblestate }",
            "State::PubliclyAccessibleState"
        ));
    }

    #[test]
    fn splits_two_asks_joined_by_and() {
        let parts = question_parts(
            "What is the size of a bool value, and how does the newtype pattern bypass the orphan rule?",
        );
        assert_eq!(
            parts,
            [
                "What is the size of a bool value",
                "how does the newtype pattern bypass the orphan rule"
            ]
        );
    }

    #[test]
    fn keeps_single_asks_whole() {
        assert!(question_parts("How do Rc and RefCell work together?").is_empty());
        assert!(question_parts("What is a trait object?").is_empty());
        assert_eq!(
            question_parts("Which chapter covers traits? Which covers channels between threads?")
                .len(),
            2
        );
    }

    #[test]
    fn char_map_round_trips_multibyte_text() {
        let text = "héllo wörld ✓ done";
        let map = CharMap::new(text);
        for (ci, (bi, _)) in text.char_indices().enumerate() {
            assert_eq!(map.to_char(bi), ci);
            assert_eq!(map.to_byte(ci), bi);
        }
        assert_eq!(map.char_len(), text.chars().count());
    }

    #[test]
    fn sentences_are_trimmed() {
        let text = "First one. Second one!  Third?";
        let got: Vec<&str> = sentence_ranges(text)
            .into_iter()
            .map(|(s, e)| &text[s..e])
            .collect();
        assert_eq!(got, ["First one.", "Second one!", "Third?"]);
    }

    #[test]
    fn bold_lines_wrap_into_the_sentence_they_continue() {
        let text = "It is a\n**deliberate non-goal** for `rmcp`. It was [replaced in the\n`2025-03-26` revision](https://example.com/spec),\nso it ships nothing.\n\n- a list item\n---\n* another";
        let got: Vec<String> = prose_sentence_ranges(text)
            .into_iter()
            .map(|(s, e)| text[s..e].replace('\n', " "))
            .collect();
        assert_eq!(
            got,
            [
                "It is a **deliberate non-goal** for `rmcp`.",
                "It was [replaced in the `2025-03-26` revision](https://example.com/spec), so it ships nothing.",
                "- a list item",
                "---",
                "* another",
            ]
        );
    }

    #[test]
    fn sentences_do_not_split_inside_inline_code() {
        let text = "The `?` operator returns early. Is `a?` valid? A stray ` tick. Next one.";
        let got: Vec<&str> = sentence_ranges(text)
            .into_iter()
            .map(|(s, e)| &text[s..e])
            .collect();
        assert_eq!(
            got,
            [
                "The `?` operator returns early.",
                "Is `a?` valid?",
                "A stray ` tick. Next one."
            ]
        );
    }

    #[test]
    fn rule_labels_stay_off_the_sentence_below() {
        let text = "r[items.enum.fieldless]\nAn enum where no constructors contain fields is called a\n*field-less enum*.";
        let got: Vec<&str> = prose_sentence_ranges(text)
            .into_iter()
            .map(|(s, e)| &text[s..e])
            .collect();
        assert_eq!(
            got,
            [
                "r[items.enum.fieldless]",
                "An enum where no constructors contain fields is called a\n*field-less enum*."
            ]
        );
    }

    #[test]
    fn prose_sentences_join_hard_wrapped_lines() {
        let text = "## Dangling References\nThe main aim of lifetimes is to prevent dangling\nreferences, which would be bad. Rust\nrejects them.\n\n- one item\n- two items";
        let got: Vec<&str> = prose_sentence_ranges(text)
            .into_iter()
            .map(|(s, e)| &text[s..e])
            .collect();
        assert_eq!(
            got,
            [
                "## Dangling References",
                "The main aim of lifetimes is to prevent dangling\nreferences, which would be bad.",
                "Rust\nrejects them.",
                "- one item",
                "- two items"
            ]
        );
    }

    #[test]
    fn prose_sentences_read_line_comments_as_wrapped_prose() {
        let text = "    /// Defaults to 64. Lines longer than this are\n    /// dropped and logged.\n    ///\n    // A plain comment ends here.\n    pub fn new() -> Self {";
        let prose = prose_text(text);
        assert_eq!(prose.len(), text.len());
        let got: Vec<String> = prose_sentence_ranges(text)
            .into_iter()
            .map(|(s, e)| prose[s..e].split_whitespace().collect::<Vec<_>>().join(" "))
            .collect();
        assert_eq!(
            got,
            [
                "Defaults to 64.",
                "Lines longer than this are dropped and logged.",
                "A plain comment ends here.",
                "pub fn new() -> Self {"
            ]
        );
    }

    #[test]
    fn prose_sentences_read_python_docstrings_as_prose() {
        let text = "def pressure():\n    \"\"\"Return the target pressure of 1.7 bar.\"\"\"\n    return 1.7\n\ndef reset():\n    '''Reset the valve. It closes\n    within two seconds.\n    '''\n    pass";
        let prose = prose_text(text);
        assert_eq!(prose.len(), text.len());
        let got: Vec<String> = prose_sentence_ranges(text)
            .into_iter()
            .map(|(s, e)| prose[s..e].split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|s| !s.is_empty())
            .collect();
        assert!(
            got.contains(&"Return the target pressure of 1.7 bar.".to_string()),
            "{got:?}"
        );
        assert!(got.contains(&"Reset the valve.".to_string()), "{got:?}");
        assert!(
            got.contains(&"It closes within two seconds.".to_string()),
            "{got:?}"
        );
    }

    #[test]
    fn prose_sentences_keep_wrapped_inline_code_and_fenced_lines_apart() {
        let text = "Why not? Often, `cargo check` is much faster than\n`cargo build` because it skips a step.\n\n```console\n$ cargo build\n   Compiling hello v0.1.0\n```\n\nDone here.";
        let got: Vec<&str> = prose_sentence_ranges(text)
            .into_iter()
            .map(|(s, e)| &text[s..e])
            .collect();
        assert_eq!(
            got,
            [
                "Why not?",
                "Often, `cargo check` is much faster than\n`cargo build` because it skips a step.",
                "```console",
                "$ cargo build",
                "Compiling hello v0.1.0",
                "```",
                "Done here."
            ]
        );
    }

    #[test]
    fn code_blocks_cover_fences_and_chunks_that_start_inside_one() {
        let text = "Intro text.\n```rust\nlet x = 1;\n```\nAfter.";
        assert_eq!(code_block_ranges(text), [(12, 34)]);
        assert_eq!(&text[12..34], "```rust\nlet x = 1;\n```");
        let tail = "let y = 2;\n}\n```\n\nProse again.";
        assert_eq!(code_block_ranges(tail), [(0, 16)]);
        let open = "Prose.\n```rust\nfn main() {";
        assert_eq!(code_block_ranges(open), [(7, 26)]);
    }

    #[test]
    fn overlap_ignores_stopwords() {
        assert!(
            lexical_overlap(
                "The borrow checker rejects aliasing",
                "borrow checker rejects mutable aliasing"
            ) > 0.99
        );
        assert!(lexical_overlap("Pythons eat mice", "borrow checker") < 0.01);
    }
}
