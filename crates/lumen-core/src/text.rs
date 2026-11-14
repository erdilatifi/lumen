use regex::Regex;
use std::sync::LazyLock;
use unicode_segmentation::UnicodeSegmentation;

static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\w+|[^\w\s]").expect("token regex"));
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_]+").expect("word regex"));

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
