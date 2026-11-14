use regex::Regex;
use std::sync::LazyLock;
use unicode_segmentation::UnicodeSegmentation;

static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\w+|[^\w\s]").expect("token regex"));
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_]+").expect("word regex"));
static ASK_BREAK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\?\s+|;\s+|,?\s+and\s+").expect("ask break regex"));

const ASK_WORDS: &[&str] = &[
    "what", "how", "which", "where", "when", "why", "who", "whose", "whom", "does", "do", "did",
    "is", "are", "was", "can", "could", "should", "would",
];

pub fn token_count(text: &str) -> usize {
    TOKEN.find_iter(text).count()
}

pub fn token_ranges(text: &str) -> Vec<(usize, usize)> {
    TOKEN
        .find_iter(text)
        .map(|m| (m.start(), m.end()))
        .collect()
}

pub fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    WORD.find_iter(text).map(|m| m.as_str().to_lowercase())
}

pub fn content_words(text: &str) -> Vec<String> {
    words(text)
        .filter(|w| w.chars().count() > 2 && !STOPWORDS.contains(&w.as_str()))
        .collect()
}

pub fn sentence_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (start, sentence) in text.split_sentence_bound_indices() {
        let trimmed_start = start + (sentence.len() - sentence.trim_start().len());
        let trimmed_end = start + sentence.trim_end().len();
        if trimmed_end > trimmed_start {
            out.push((trimmed_start, trimmed_end));
        }
    }
    out
}

fn starts_block(line: &str) -> bool {
    let line = line.trim_start();
    line.is_empty()
        || line.starts_with(['#', '-', '*', '+', '>', '|', '`', '<'])
        || line
            .split_once(". ")
            .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

pub fn prose_sentence_ranges(text: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut joined = String::with_capacity(text.len());
    for (i, line) in lines.iter().enumerate() {
        joined.push_str(line);
        if let Some(next) = lines.get(i + 1) {
            let wrapped = !starts_block(line) && !starts_block(next);
            joined.push(if wrapped { ' ' } else { '\n' });
        }
    }
    sentence_ranges(&joined)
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
