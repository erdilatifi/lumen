use std::collections::HashSet;
use std::sync::LazyLock;

use lumen_core::events::EvidenceSpan;
use lumen_core::text::{char_slice, is_content_word, lexical_overlap, prose_sentence_ranges};
use regex::Regex;

use crate::typed::{self, Glossary};

const ON_TOPIC: f32 = 0.4;
const CLOSE_ENOUGH: f32 = 0.3;
const NEGATION_MIN_WORDS: usize = 4;
const MAX_EXTRA_WORDS: usize = 2;
const NEGATIONS: &[&str] = &["cannot", "never", "no", "none", "not", "nothing", "without"];
const LABEL_FOLLOWERS: &[&str] = &["are", "can", "does", "has", "have", "is", "was", "were"];
const VERSION_LEADS: &[&str] = &["v", "version"];
const FILLERS: &[&str] = &[
    "a", "amount", "amounts", "an", "be", "comes", "equals", "is", "on", "set", "stands", "the",
    "to", "total", "totals", "was",
];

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

fn tokens(text: &str) -> Vec<String> {
    text.replace('\u{2019}', "'")
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '_')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn flipped(claim: &[String], evidence: &[String]) -> bool {
    let negation = |w: &String| NEGATIONS.contains(&w.as_str());
    let claim = match claim.split_first() {
        Some((first, rest)) if first == "yes" || first == "no" => rest,
        _ => claim,
    };
    let bare: Vec<&String> = claim.iter().filter(|w| !negation(w)).collect();
    if bare.len() < NEGATION_MIN_WORDS {
        return false;
    }
    let negates = bare.len() != claim.len();
    let kept: Vec<usize> = (0..evidence.len())
        .filter(|&i| !negation(&evidence[i]))
        .collect();
    kept.windows(bare.len()).any(|at| {
        at.iter().zip(&bare).all(|(&i, word)| evidence[i] == **word)
            && evidence[at[0]..=at[at.len() - 1]].iter().any(negation) != negates
    })
}

fn contradicts(claim: &str, other: &str) -> bool {
    let evidence = EvidenceSpan {
        source_tag: String::new(),
        document_id: String::new(),
        revision: 0,
        start: 0,
        end: other.chars().count(),
        text: other.to_string(),
        score: 0.0,
    };
    typed::check(claim, &[evidence], &Glossary::default(), &typed::ALL).is_some()
}

fn values_differ(first: &str, second: &str) -> bool {
    contradicts(first, second)
        && contradicts(second, first)
        && one_value_changed(&tokens(first), &tokens(second))
}

#[derive(Default)]
struct Change<'a> {
    at: usize,
    old: Vec<&'a str>,
    new: Vec<&'a str>,
}

fn shared_lengths(a: &[String], b: &[String]) -> Vec<Vec<usize>> {
    let mut lengths = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lengths[i][j] = if a[i] == b[j] {
                lengths[i + 1][j + 1] + 1
            } else {
                lengths[i + 1][j].max(lengths[i][j + 1])
            };
        }
    }
    lengths
}

fn changes<'a>(a: &'a [String], b: &'a [String]) -> (Vec<Change<'a>>, Vec<&'a str>) {
    let lengths = shared_lengths(a, b);
    let (mut i, mut j) = (0, 0);
    let (mut found, mut shared) = (Vec::new(), Vec::new());
    let mut open: Option<Change> = None;
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            found.extend(open.take());
            shared.push(a[i].as_str());
            (i, j) = (i + 1, j + 1);
            continue;
        }
        let change = open.get_or_insert_with(|| Change {
            at: i,
            ..Change::default()
        });
        if j == b.len() || (i < a.len() && lengths[i + 1][j] >= lengths[i][j + 1]) {
            change.old.push(&a[i]);
            i += 1;
        } else {
            change.new.push(&b[j]);
            j += 1;
        }
    }
    found.extend(open);
    for change in &mut found {
        change.old.retain(|w| !FILLERS.contains(w));
        change.new.retain(|w| !FILLERS.contains(w));
    }
    (found, shared)
}

fn one_value_changed(a: &[String], b: &[String]) -> bool {
    let (found, shared) = changes(a, b);
    let (replaced, added): (Vec<Change>, Vec<Change>) = found
        .into_iter()
        .partition(|c| !c.old.is_empty() && !c.new.is_empty());
    let [change] = replaced.as_slice() else {
        return false;
    };
    let subject =
        |w: &str| is_content_word(w) && !FILLERS.contains(&w) && !VERSION_LEADS.contains(&w);
    let subjects = shared.iter().filter(|w| subject(w)).count();
    let extra: usize = added.iter().map(|c| c.old.len() + c.new.len()).sum();
    let named_before = a[..change.at]
        .iter()
        .any(|w| subject(w) && shared.contains(&w.as_str()));
    named_before
        && extra <= if subjects > 1 { MAX_EXTRA_WORDS } else { 0 }
        && !labels(&a[change.at..], &change.old)
}

fn labels(from_change: &[String], old: &[&str]) -> bool {
    let [number] = old else {
        return false;
    };
    number.chars().all(|c| c.is_ascii_digit())
        && from_change
            .iter()
            .skip_while(|w| w.as_str() != *number)
            .nth(1)
            .is_some_and(|w| LABEL_FOLLOWERS.contains(&w.as_str()))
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
                    && !named.contains(&(*sentence, *rival))
                    && !named.contains(&(*other, *document))
                    && conflict(sentence, other)
                {
                    named.insert((*sentence, *rival));
                    named.insert((*other, *document));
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
