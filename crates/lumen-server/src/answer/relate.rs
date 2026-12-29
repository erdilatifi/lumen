use std::collections::BTreeSet;
use std::sync::LazyLock;

use lumen_core::pack::Source;
use lumen_core::text::{content_words, mentions};
use regex::Regex;

const SHARED_WORDS: usize = 2;
const SHARED_PART: f32 = 0.6;

static NAMES_FILES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
        \b(?:my|our|these|those|this|uploaded|attached|indexed)\s+(?:[\w-]+\s+)?
            (?:files?|documents?|docs|sources?|notes|folders?|pdfs?|papers?|reports?|contracts?|manuals?|handbooks?|collections?)\b
        | \b(?:in|from|to)\s+the\s+(?:files|documents|docs|notes|sources|handbook|manual)\b",
    )
    .expect("file reference regex")
});

pub(super) fn names_the_files(question: &str) -> bool {
    NAMES_FILES.is_match(question)
}

fn on_topic(question: &str, sources: &[Source]) -> bool {
    let words: BTreeSet<String> = content_words(question).into_iter().collect();
    sources.iter().any(|source| {
        let text = source.text.to_lowercase();
        let shared = words.iter().filter(|w| mentions(&text, w)).count();
        shared >= SHARED_WORDS && shared as f32 >= SHARED_PART * words.len() as f32
    })
}

pub(super) fn about_the_sources(question: &str, sources: &[Source]) -> bool {
    names_the_files(question) || on_topic(question, sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(text: &str) -> Source {
        Source {
            tag: "S1".into(),
            document_id: "d".into(),
            revision: 1,
            chunk_ids: vec![],
            start: 0,
            end: 0,
            text: text.into(),
            tokens: 0,
            score: 0.0,
        }
    }

    #[test]
    fn a_question_can_name_the_files() {
        for question in [
            "What do my files say about lunch?",
            "Is parking free according to the handbook?",
            "Summarise this signed contract",
        ] {
            assert!(names_the_files(question), "{question}");
        }
        for question in [
            "What is the source of the Nile?",
            "Which image file format is the smallest?",
            "How do I open a file in Python?",
        ] {
            assert!(!names_the_files(question), "{question}");
        }
    }

    #[test]
    fn one_shared_word_is_not_the_same_topic() {
        let sources = [source(
            "The office opens at 8 and the refund window is 30 days.",
        )];
        assert!(about_the_sources(
            "How long is the refund window?",
            &sources
        ));
        assert!(!about_the_sources(
            "Which office did Lincoln hold in 1862?",
            &sources
        ));
        assert!(!about_the_sources("Refund?", &[]));
    }
}
