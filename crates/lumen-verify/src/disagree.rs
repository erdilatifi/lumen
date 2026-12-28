use std::collections::HashSet;
use std::sync::LazyLock;

use lumen_core::text::{char_slice, lexical_overlap, prose_sentence_ranges};
use regex::Regex;

use crate::claims::{flipped, tokens};
use crate::typed::values_differ;

const ON_TOPIC: f32 = 0.4;
const CLOSE_ENOUGH: f32 = 0.3;

static CLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:[01]?\d|2[0-3]):[0-5]\d\b").expect("clock regex"));

const CONDITIONS: &[&str] = &[
    "after",
    "before",
    "during",
    "except",
    "for",
    "if",
    "only",
    "otherwise",
    "unless",
    "until",
    "when",
    "while",
    "with",
    "without",
];
const OPPOSITES: &[(&str, &str)] = &[
    ("allowed", "forbidden"),
    ("allowed", "prohibited"),
    ("enabled", "disabled"),
    ("included", "excluded"),
    ("mandatory", "optional"),
    ("open", "closed"),
    ("possible", "impossible"),
    ("required", "optional"),
    ("valid", "invalid"),
];

#[derive(Debug, Clone, Copy)]
pub struct Passage<'a> {
    pub document: &'a str,
    pub text: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub document: String,
    pub sentence: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disagreement {
    pub first: Said,
    pub second: Said,
}

pub fn disagreements(statements: &[&str], passages: &[Passage]) -> Vec<Disagreement> {
    let mut seen = HashSet::new();
    let sentences: Vec<(&str, &str)> = passages
        .iter()
        .flat_map(|p| sentences(p.text).into_iter().map(|s| (p.document, s)))
        .filter(|said| seen.insert(*said))
        .collect();
    let mut named = HashSet::new();
    let mut found = Vec::new();
    for statement in statements {
        let on_topic: Vec<&(&str, &str)> = sentences
            .iter()
            .filter(|(_, s)| lexical_overlap(statement, s) >= ON_TOPIC)
            .collect();
        for (at, (document, sentence)) in on_topic.iter().enumerate() {
            for (rival, other) in &on_topic[at + 1..] {
                if document != rival
                    && !named.contains(&(*document, *rival))
                    && conflict(sentence, other)
                {
                    named.insert((*document, *rival));
                    named.insert((*rival, *document));
                    found.push(Disagreement {
                        first: said(document, sentence),
                        second: said(rival, other),
                    });
                }
            }
        }
    }
    found
}

fn said(document: &str, sentence: &str) -> Said {
    Said {
        document: document.to_string(),
        sentence: sentence.to_string(),
    }
}

pub fn conflict(first: &str, second: &str) -> bool {
    let near = lexical_overlap(first, second).max(lexical_overlap(second, first));
    if near < CLOSE_ENOUGH {
        return false;
    }
    let (a, b) = (tokens(first), tokens(second));
    conditions(&a) == conditions(&b)
        && (flipped(&a, &b)
            || flipped(&b, &a)
            || opposite(&a, &b)
            || clocks_differ(first, second)
            || values_differ(first, second))
}

fn sentences(text: &str) -> Vec<&str> {
    prose_sentence_ranges(text)
        .into_iter()
        .map(|(start, end)| char_slice(text, start, end).trim())
        .filter(|s| !s.is_empty())
        .collect()
}

fn conditions(words: &[String]) -> HashSet<&str> {
    words
        .iter()
        .map(String::as_str)
        .filter(|w| CONDITIONS.contains(w))
        .collect()
}

fn opposite(a: &[String], b: &[String]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut changed = a.iter().zip(b).filter(|(x, y)| x != y);
    let (Some((x, y)), None) = (changed.next(), changed.next()) else {
        return false;
    };
    OPPOSITES
        .iter()
        .any(|(one, two)| (x == one && y == two) || (x == two && y == one))
}

fn clocks_differ(first: &str, second: &str) -> bool {
    let times = |text| {
        CLOCK
            .find_iter(text)
            .map(|m| m.as_str())
            .collect::<Vec<_>>()
    };
    let rest = |text| tokens(&CLOCK.replace_all(text, " "));
    let (a, b) = (times(first), times(second));
    !a.is_empty() && a.len() == b.len() && a != b && rest(first) == rest(second)
}
