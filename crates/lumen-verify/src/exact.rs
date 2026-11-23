use std::collections::{BTreeSet, HashSet};
use std::sync::LazyLock;

use lumen_core::text::CharMap;
use regex::Regex;
use serde::Deserialize;

use crate::format::Reason;

pub const MIN_TOKENS: usize = 4;
pub const MAX_OCCURRENCES: usize = 16;

const ABBREVIATIONS: [&str; 12] = [
    "e.g", "i.e", "vs", "dr", "mr", "mrs", "ms", "no", "st", "cf", "fig", "etc",
];
const PUNCTUATION: &str = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";
const TRAILING: &str = ".!?;:,";
const QUOTES: &str = "\"'";
const CLOSERS: &str = "\"')]";
const ENDS: &str = ".!?";
const MARK: &str = "(?:[-*•]|(?:[0-9]{1,2}|[a-z])[.)])";

static WS: LazyLock<String> = LazyLock::new(|| {
    let class: String = ('\0'..='\u{3000}')
        .filter(|c| is_whitespace(*c))
        .map(|c| format!("\\x{{{:x}}}", c as u32))
        .collect();
    format!("[{class}]")
});
static CITATION_GAP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"{}*\[S[0-9]+\]", *WS)).expect("citation gap"));
static LIST_MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^{MARK}{}+", *WS)).expect("list mark"));
static MARK_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^{MARK}$")).expect("mark only"));
static TAGS_ONLY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^\[S[0-9]+\](?:{}*\[S[0-9]+\])*$", *WS)).expect("tags only")
});

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CueFile {
    anaphors: Vec<String>,
    attribution: Vec<String>,
    condition: Vec<String>,
    negation: Vec<String>,
    refutation: Vec<String>,
    scope: Vec<String>,
    supersession: Vec<String>,
}

enum Cue {
    Suffix(String),
    Words(Vec<String>),
}

struct Cues {
    anaphors: Vec<String>,
    attribution: Vec<Cue>,
    condition: Vec<Cue>,
    negation: Vec<Cue>,
    scope: Vec<Cue>,
}

static CUES: LazyLock<Cues> = LazyLock::new(|| {
    let file: CueFile = serde_json::from_str(include_str!("../../../configs/exact-cues.json"))
        .expect("configs/exact-cues.json");
    let list = |lists: &[&Vec<String>]| -> Vec<Cue> {
        lists
            .iter()
            .flat_map(|l| l.iter())
            .map(|c| cue(c))
            .collect()
    };
    Cues {
        attribution: list(&[&file.attribution]),
        condition: list(&[&file.condition]),
        negation: list(&[&file.negation, &file.refutation]),
        scope: list(&[&file.scope, &file.supersession]),
        anaphors: file.anaphors,
    }
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canonical {
    pub text: Vec<char>,
    pub origin: Vec<usize>,
}

impl Canonical {
    pub fn string(&self) -> String {
        self.text.iter().collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Occurrence {
    pub passage: usize,
    pub start: usize,
    pub end: usize,
    pub canonical_start: usize,
    pub canonical_end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sentence {
    pub start: usize,
    pub end: usize,
    pub paragraph: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Windows {
    pub lead: String,
    pub tail: String,
    pub quote: String,
    pub previous: String,
    pub next: String,
    pub introducer: String,
    pub heading: String,
}

pub struct PassageForm {
    pub canonical: Canonical,
    lower: Vec<char>,
    pub sentences: Vec<Sentence>,
}

impl PassageForm {
    pub fn new(text: &str) -> Self {
        let canonical = canonical(text);
        let lower = canonical
            .text
            .iter()
            .map(|&c| {
                if c == '\n' {
                    ' '
                } else {
                    c.to_ascii_lowercase()
                }
            })
            .collect();
        let sentences = passage_sentences(&canonical.text);
        Self {
            canonical,
            lower,
            sentences,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub reasons: Vec<Reason>,
    pub occurrences: Vec<Occurrence>,
}

struct Context<'a> {
    known: &'a HashSet<String>,
    previous_answer: String,
    next_answer: String,
    edge: String,
}

pub fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{85}' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

fn is_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

fn is_removed(c: char) -> bool {
    matches!(
        c,
        '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{ad}'
    )
}

fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn is_punctuation(c: char) -> bool {
    PUNCTUATION.contains(c)
}

fn is_passage_blank(c: char) -> bool {
    c == ' ' || c == '\n'
}

pub fn is_word_char(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric()
    } else {
        !is_whitespace(c) && !is_removed(c)
    }
}

fn lower(text: &str) -> String {
    text.chars().map(|c| c.to_ascii_lowercase()).collect()
}

fn slice(text: &[char], start: usize, end: usize) -> String {
    let end = end.min(text.len());
    if start < end {
        text[start..end].iter().collect()
    } else {
        String::new()
    }
}

fn fold(c: char) -> Option<&'static str> {
    match c {
        '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' | '\u{2032}' => Some("'"),
        '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{201f}' | '\u{2033}' => Some("\""),
        '\u{2010}'..='\u{2015}' | '\u{2212}' => Some("-"),
        '\u{2026}' => Some("..."),
        _ => None,
    }
}

pub fn canonical(text: &str) -> Canonical {
    let mut chars = Vec::new();
    let mut origin = Vec::new();
    let mut run: Option<usize> = None;
    let mut breaks = 0;
    let mut previous = '\0';
    for (i, c) in text.chars().enumerate() {
        if is_removed(c) {
            continue;
        }
        if is_whitespace(c) {
            if run.is_none() {
                run = Some(i);
                breaks = 0;
            }
            if is_break(c) && !(c == '\n' && previous == '\r') {
                breaks += 1;
            }
            previous = c;
            continue;
        }
        previous = c;
        if let Some(at) = run.take()
            && !chars.is_empty()
        {
            let gap: &[char] = match breaks {
                0 => &[' '],
                1 => &['\n'],
                _ => &['\n', '\n'],
            };
            chars.extend_from_slice(gap);
            origin.extend(std::iter::repeat_n(at, gap.len()));
        }
        match fold(c) {
            Some(folded) => {
                for f in folded.chars() {
                    chars.push(f);
                    origin.push(i);
                }
            }
            None => {
                chars.push(c);
                origin.push(i);
            }
        }
    }
    Canonical {
        text: chars,
        origin,
    }
}

pub fn tokens(text: &str) -> Vec<String> {
    text.replace('\n', " ")
        .split(' ')
        .map(|piece| piece.trim_matches(is_punctuation))
        .filter(|token| token.chars().any(is_word_char))
        .map(lower)
        .collect()
}

pub fn strip_citations(sentence: &str) -> String {
    let text = CITATION_GAP.replace_all(sentence, "");
    let text = LIST_MARK.replacen(text.trim_start_matches(is_whitespace), 1, "");
    text.split(is_whitespace)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn trim(text: &str) -> (String, String) {
    let mut text = text.to_string();
    let mut removed = String::new();
    loop {
        let core = text.trim_matches([' ', '\n']);
        let right = core.trim_end_matches(|c| TRAILING.contains(c));
        let out = right.trim_matches(|c| QUOTES.contains(c));
        if out == text {
            return (text, removed);
        }
        let left = right.len() - right.trim_start_matches(|c| QUOTES.contains(c)).len();
        removed.push_str(&right[..left]);
        removed.push_str(&right[left + out.len()..]);
        removed.push_str(&core[right.len()..]);
        text = out.to_string();
    }
}

pub fn claim(sentence: &str) -> (String, String) {
    trim(&canonical(&strip_citations(sentence)).string())
}

fn edge(text: &[char], outside: isize, beyond: isize) -> bool {
    let at = |i: isize| usize::try_from(i).ok().and_then(|i| text.get(i)).copied();
    match at(outside) {
        None | Some(' ') => true,
        Some(c) if !is_punctuation(c) => false,
        Some(_) => at(beyond).is_none_or(|c| c == ' ' || is_punctuation(c)),
    }
}

fn locate_all(needle: &[char], text: &[char]) -> Vec<(usize, usize)> {
    if needle.is_empty() || needle.len() > text.len() {
        return Vec::new();
    }
    (0..=text.len() - needle.len())
        .filter(|&at| text[at..at + needle.len()] == *needle)
        .map(|at| (at, at + needle.len()))
        .filter(|&(at, end)| {
            let (at, end) = (at as isize, end as isize);
            edge(text, at - 1, at - 2) && edge(text, end, end + 1)
        })
        .collect()
}

pub fn find_all(sentence: &str, forms: &[PassageForm], allowed: &[usize]) -> Vec<Occurrence> {
    let (text, _) = claim(sentence);
    if tokens(&text).len() < MIN_TOKENS {
        return Vec::new();
    }
    let needle: Vec<char> = text.chars().map(|c| c.to_ascii_lowercase()).collect();
    let mut out = Vec::new();
    for &index in allowed {
        let form = &forms[index];
        for (start, end) in locate_all(&needle, &form.lower) {
            out.push(Occurrence {
                passage: index,
                start: form.canonical.origin[start],
                end: form.canonical.origin[end - 1] + 1,
                canonical_start: start,
                canonical_end: end,
            });
            if out.len() > MAX_OCCURRENCES {
                return out;
            }
        }
    }
    out
}

pub fn abbreviated(text: &[char], dot: usize, after: usize, blank: fn(char) -> bool) -> bool {
    if text[dot] != '.' {
        return false;
    }
    let begin = text[..dot]
        .iter()
        .rposition(|&c| blank(c))
        .map_or(0, |i| i + 1);
    let word: String = text[begin..dot].iter().collect();
    let word = word.trim_start_matches(is_punctuation);
    let mut chars = word.chars();
    let capital = matches!((chars.next(), chars.next()), (Some('A'..='Z'), None));
    if capital || ABBREVIATIONS.contains(&word.to_lowercase().as_str()) {
        return true;
    }
    text[after..]
        .iter()
        .find(|&&c| !blank(c))
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

fn opens_block(rest: &[char]) -> bool {
    match rest {
        ['#', ..] => true,
        ['-' | '*' | '•', ' ', ..] => true,
        _ => {
            let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
            matches!(digits, 1 | 2)
                && matches!(rest.get(digits), Some('.' | ')'))
                && rest.get(digits + 1) == Some(&' ')
        }
    }
}

fn paragraph_breaks(text: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        if text[i] == '\n' {
            if text.get(i + 1) == Some(&'\n') {
                out.push((i, i + 2));
                i += 2;
                continue;
            }
            if opens_block(&text[i + 1..]) {
                out.push((i, i + 1));
            }
        }
        i += 1;
    }
    out
}

pub fn passage_sentences(text: &[char]) -> Vec<Sentence> {
    let breaks = paragraph_breaks(text);
    let starts = std::iter::once(0).chain(breaks.iter().map(|b| b.1));
    let ends = breaks
        .iter()
        .map(|b| b.0)
        .chain(std::iter::once(text.len()));
    let mut out = Vec::new();
    for (paragraph, (low, high)) in starts.zip(ends).enumerate() {
        let mut start = low;
        let mut i = low;
        while i < high {
            if ENDS.contains(text[i]) {
                let mut k = i + 1;
                while k < high && CLOSERS.contains(text[k]) {
                    k += 1;
                }
                if k == high || is_passage_blank(text[k]) {
                    if !abbreviated(text, i, k, is_passage_blank) {
                        out.push(Sentence {
                            start,
                            end: k,
                            paragraph,
                        });
                        start = k;
                        while start < high && is_passage_blank(text[start]) {
                            start += 1;
                        }
                    }
                    i = k;
                    continue;
                }
            }
            i += 1;
        }
        if start < high {
            out.push(Sentence {
                start,
                end: high,
                paragraph,
            });
        }
    }
    out
}

fn is_heading(block: &[Sentence], text: &[char]) -> bool {
    let whole = slice(text, block[0].start, block[block.len() - 1].end);
    let stripped = whole.trim_matches(is_space);
    if stripped.starts_with('#') {
        return true;
    }
    let count = tokens(stripped).len();
    let short = block.len() == 1 && (1..=10).contains(&count);
    short && !stripped.ends_with(['.', '!', '?', ',', ':'])
}

pub fn windows(form: &PassageForm, start: usize, end: usize) -> Windows {
    let text = &form.canonical.text;
    let all = &form.sentences;
    let inside: Vec<usize> = (0..all.len())
        .filter(|&i| all[i].start < end && all[i].end > start)
        .collect();
    let (Some(&first_index), Some(&last_index)) = (inside.first(), inside.last()) else {
        return Windows::default();
    };
    let (first, last) = (all[first_index], all[last_index]);
    let neighbour = |index: Option<usize>| {
        index
            .and_then(|i| all.get(i))
            .map_or_else(String::new, |s| slice(text, s.start, s.end))
    };
    let count = all.last().map_or(0, |s| s.paragraph + 1);
    let mut paragraphs: Vec<Vec<Sentence>> = vec![Vec::new(); count];
    for s in all {
        paragraphs[s.paragraph].push(*s);
    }
    let introducer = first
        .paragraph
        .checked_sub(1)
        .and_then(|p| paragraphs[p].last())
        .map_or_else(String::new, |s| slice(text, s.start, s.end));
    let heading = (0..first.paragraph)
        .rev()
        .map(|p| &paragraphs[p])
        .find(|block| !block.is_empty() && is_heading(block, text))
        .map_or_else(String::new, |block| {
            slice(text, block[0].start, block[block.len() - 1].end)
        });
    let mark = LIST_MARK
        .find(&slice(text, first.start, start))
        .map_or(0, |m| m.as_str().chars().count());
    Windows {
        lead: slice(text, first.start + mark, start),
        tail: slice(text, end, last.end),
        quote: slice(text, first.start, last.end),
        previous: neighbour(first_index.checked_sub(1)),
        next: neighbour(Some(last_index + 1)),
        introducer: if introducer.trim_end_matches(is_space).ends_with(':') {
            introducer
        } else {
            String::new()
        },
        heading,
    }
}

fn pieces(answer: &[char]) -> Vec<(usize, usize)> {
    let mut cuts = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < answer.len() {
        if !is_whitespace(answer[i]) {
            i += 1;
            continue;
        }
        let run = i;
        while i < answer.len() && is_whitespace(answer[i]) {
            i += 1;
        }
        let breaks = answer[run..i].iter().any(|&c| is_break(c));
        let ends = run > 0 && ENDS.contains(answer[run - 1]);
        if breaks || (ends && !abbreviated(answer, run - 1, i, is_whitespace)) {
            cuts.push((start, run));
            start = i;
        }
    }
    cuts.push((start, answer.len()));
    cuts.into_iter()
        .filter_map(|(low, high)| {
            let piece = &answer[low..high];
            let lead = piece.iter().take_while(|&&c| is_whitespace(c)).count();
            let tail = piece
                .iter()
                .rev()
                .take_while(|&&c| is_whitespace(c))
                .count();
            (lead < piece.len()).then_some((low + lead, high - tail))
        })
        .collect()
}

pub fn sentences(answer: &str) -> Vec<(usize, usize)> {
    let chars: Vec<char> = answer.chars().collect();
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut mark: Option<(usize, usize)> = None;
    for (start, end) in pieces(&chars) {
        let text = slice(&chars, start, end);
        if mark.is_none() && !out.is_empty() && TAGS_ONLY.is_match(&text) {
            let last = out.len() - 1;
            out[last].1 = end;
        } else if MARK_ONLY.is_match(&text) {
            mark = Some(mark.map_or((start, end), |m| (m.0, end)));
        } else {
            out.push((mark.map_or(start, |m| m.0), end));
            mark = None;
        }
    }
    out.extend(mark);
    out.into_iter()
        .filter(|&(s, e)| chars[s..e].iter().any(|&c| is_word_char(c)))
        .collect()
}

pub fn answer_sentences(answer: &str) -> Vec<(usize, usize)> {
    let map = CharMap::new(answer);
    sentences(answer)
        .into_iter()
        .map(|(s, e)| (map.to_byte(s), map.to_byte(e)))
        .collect()
}

fn cue(raw: &str) -> Cue {
    if raw.starts_with('\'') && !raw.contains(' ') {
        Cue::Suffix(raw.to_string())
    } else {
        Cue::Words(tokens(raw))
    }
}

fn has_cue(text: &str, cues: &[Cue]) -> bool {
    let words = tokens(text);
    cues.iter().any(|cue| match cue {
        Cue::Suffix(suffix) => words.iter().any(|w| w.ends_with(suffix.as_str())),
        Cue::Words(needle) => {
            !needle.is_empty() && words.windows(needle.len()).any(|w| w == needle.as_slice())
        }
    })
}

fn unknown_capital(text: &str, known: &HashSet<String>) -> bool {
    text.replace('\n', " ").split(' ').any(|piece| {
        let word = piece.trim_matches(is_punctuation);
        let marked = word
            .chars()
            .any(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
        marked && !known.contains(&lower(word))
    })
}

fn is_version(word: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    match word.strip_prefix('v') {
        Some(rest) => digits(rest),
        None => {
            let parts: Vec<&str> = word.split('.').collect();
            parts.len() >= 2 && parts.iter().all(|p| digits(p))
        }
    }
}

fn dated(text: &str, known: &HashSet<String>) -> bool {
    tokens(text).iter().any(|word| {
        let year = word.len() == 4
            && word.chars().all(|c| c.is_ascii_digit())
            && word
                .parse::<u32>()
                .is_ok_and(|y| (1500..=2099).contains(&y));
        (year || is_version(word)) && !known.contains(word)
    })
}

fn closes(text: &[char]) -> bool {
    let ends_closed = |t: &[char]| {
        let open = t.iter().rposition(|c| !CLOSERS.contains(*c));
        open.is_some_and(|i| ENDS.contains(t[i]))
    };
    ends_closed(text) || (text.last() == Some(&'\n') && ends_closed(&text[..text.len() - 1]))
}

fn cut(form: &PassageForm, start: usize, end: usize) -> bool {
    let inside: Vec<&Sentence> = form
        .sentences
        .iter()
        .filter(|s| s.start < end && s.end > start)
        .collect();
    let (Some(first), Some(last)) = (inside.first(), inside.last()) else {
        return false;
    };
    let (low, high) = (first.start, last.end);
    let text = &form.canonical.text;
    let initial = text[low..high].iter().find(|&&c| is_word_char(c));
    if low == 0 && initial.is_some_and(|c| c.is_ascii_lowercase()) {
        return true;
    }
    high == text.len() && !closes(&text[low..high])
}

fn rules(
    form: &PassageForm,
    occurrence: &Occurrence,
    claim: &str,
    context: &Context,
) -> BTreeSet<Reason> {
    let (start, end) = (occurrence.canonical_start, occurrence.canonical_end);
    let w = windows(form, start, end);
    let mut found = BTreeSet::new();
    let previous = [
        w.previous.as_str(),
        w.introducer.as_str(),
        context.previous_answer.as_str(),
    ];
    let partial = w.lead.chars().chain(w.tail.chars()).any(is_word_char);
    if partial || cut(form, start, end) {
        found.insert(Reason::ContextPartial);
    }
    let found_text: String = form.canonical.text[start..end]
        .iter()
        .map(|&c| if c == '\n' { ' ' } else { c })
        .collect();
    let anaphor = tokens(claim)
        .first()
        .is_some_and(|t| CUES.anaphors.contains(t));
    if found_text != claim
        || anaphor
        || unknown_capital(&w.heading, context.known)
        || unknown_capital(&w.introducer, context.known)
    {
        found.insert(Reason::ContextEntity);
    }
    let quoted = [&w.lead, &w.tail, &context.edge]
        .iter()
        .any(|t| t.contains('"'));
    if quoted || previous.iter().any(|t| has_cue(t, &CUES.attribution)) {
        found.insert(Reason::ContextAttribution);
    }
    if w.quote
        .trim_end_matches(|c| CLOSERS.contains(c))
        .ends_with('?')
        || context.edge.contains('?')
        || previous.iter().any(|t| has_cue(t, &CUES.condition))
    {
        found.insert(Reason::ContextCondition);
    }
    let around = [
        &w.previous,
        &w.next,
        &w.introducer,
        &w.heading,
        &context.previous_answer,
        &context.next_answer,
    ];
    if around.iter().any(|t| has_cue(t, &CUES.negation)) {
        found.insert(Reason::ContextNegation);
    }
    if !w.introducer.is_empty()
        || context
            .previous_answer
            .trim_matches(is_whitespace)
            .ends_with(':')
        || [&w.heading, &w.next]
            .iter()
            .any(|t| has_cue(t, &CUES.scope))
        || dated(&w.heading, context.known)
    {
        found.insert(Reason::ContextScope);
    }
    found
}

pub fn known(question: &str, answer: &str) -> HashSet<String> {
    tokens(&canonical(question).string())
        .into_iter()
        .chain(tokens(&canonical(answer).string()))
        .collect()
}

fn filled(held: &str) -> Option<String> {
    let text = canonical(held).string();
    (!tokens(&text).is_empty()).then_some(text)
}

pub fn decide(
    held: &[&str],
    index: usize,
    forms: &[PassageForm],
    allowed: &[usize],
    known: &HashSet<String>,
) -> Decision {
    let found = find_all(held[index], forms, allowed);
    if found.is_empty() {
        return Decision {
            reasons: vec![Reason::NotVerbatim],
            occurrences: Vec::new(),
        };
    }
    let (text, edge) = claim(held[index]);
    let context = Context {
        known,
        previous_answer: held[..index]
            .iter()
            .rev()
            .find_map(|t| filled(t))
            .unwrap_or_default(),
        next_answer: held[index + 1..]
            .iter()
            .find_map(|t| filled(t))
            .unwrap_or_default(),
        edge,
    };
    let mut reasons = BTreeSet::new();
    if found.len() > MAX_OCCURRENCES {
        reasons.insert(Reason::ContextRepeated);
    }
    let kept: Vec<Occurrence> = found.into_iter().take(MAX_OCCURRENCES).collect();
    for occurrence in &kept {
        reasons.extend(rules(
            &forms[occurrence.passage],
            occurrence,
            &text,
            &context,
        ));
    }
    Decision {
        reasons: reasons.into_iter().collect(),
        occurrences: kept,
    }
}
