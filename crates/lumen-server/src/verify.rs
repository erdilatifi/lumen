use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use lumen_core::events::{ClaimCheck, EvidenceSpan};
use lumen_core::pack::Source;
use lumen_core::text::{
    CharMap, code_block_ranges, content_words, lexical_overlap, prose_sentence_ranges, prose_text,
    sentence_ranges,
};
use lumen_core::traits::Verifier;
use lumen_core::types::{Chunk, Verdict};
use regex::Regex;

static CITATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[(S\d+)\]").expect("citation regex"));
static LEADING_TAGS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*\[S\d+\])+").expect("leading tags regex"));

static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d+(?:[.,]\d+)*").expect("number regex"));
static WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*").expect("word regex")
});

static FIELD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z_][a-z0-9_]*: \S.*,$").expect("field regex"));

const PREMISES: usize = 3;
const PROSE_MIN: f32 = 0.25;
const CODE_MIN: f32 = 0.4;
const MIN_CODE_LINE: usize = 8;
const MAX_CODE_LINE: usize = 160;
const MIN_VERBATIM_WORDS: usize = 4;
const ABBREVIATIONS: [(&str, &str); 7] = [
    ("max", "maximum"),
    ("min", "minimum"),
    ("len", "length"),
    ("err", "error"),
    ("msg", "message"),
    ("req", "request"),
    ("cfg", "config"),
];
const NUMBER_WORDS: [&str; 13] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve",
];

pub fn citations(sentence: &str) -> Vec<String> {
    let mut tags: Vec<String> = CITATION
        .captures_iter(sentence)
        .map(|c| c[1].to_string())
        .collect();
    tags.dedup();
    tags
}

pub fn answer_sentences(answer: &str) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (s, e) in sentence_ranges(answer) {
        let lead = LEADING_TAGS.find(&answer[s..e]).map_or(0, |m| m.end());
        match out.last_mut() {
            Some(prev) if lead > 0 => {
                prev.1 = s + lead;
                let rest =
                    s + lead + answer[s + lead..e].len() - answer[s + lead..e].trim_start().len();
                if rest < e {
                    out.push((rest, e));
                }
            }
            _ => out.push((s, e)),
        }
    }
    out
}

pub fn strip_citations(sentence: &str) -> String {
    CITATION
        .replace_all(sentence, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub struct Thresholds {
    pub supported: f32,
    pub partial: f32,
}

pub fn thresholds(verifier_id: &str) -> Thresholds {
    if verifier_id == "lexical" {
        Thresholds {
            supported: 0.6,
            partial: 0.35,
        }
    } else {
        Thresholds {
            supported: 0.5,
            partial: 0.2,
        }
    }
}

struct Premise {
    tag: String,
    document_id: String,
    revision: u32,
    start: usize,
    end: usize,
    text: String,
}

fn premises(sources: &[Source], chunks: &HashMap<String, Chunk>, tags: &[String]) -> Vec<Premise> {
    let chosen: Vec<&Source> = if tags.is_empty() {
        sources.iter().collect()
    } else {
        sources.iter().filter(|s| tags.contains(&s.tag)).collect()
    };
    let mut out = Vec::new();
    for source in chosen {
        for chunk in source.chunk_ids.iter().filter_map(|id| chunks.get(id)) {
            let map = CharMap::new(&chunk.text);
            let prose = prose_text(&chunk.text);
            for (s, e) in prose_sentence_ranges(&chunk.text) {
                let text = collapse(&prose[s..e]);
                if text.chars().count() < 12 {
                    continue;
                }
                out.push(Premise {
                    tag: source.tag.clone(),
                    document_id: chunk.document_id.clone(),
                    revision: chunk.revision,
                    start: chunk.start + map.to_char(s),
                    end: chunk.start + map.to_char(e),
                    text,
                });
            }
        }
    }
    out
}

pub fn check(
    verifier: &dyn Verifier,
    sentence_index: usize,
    sentence: &str,
    offsets: (usize, usize),
    sources: &[Source],
    chunks: &HashMap<String, Chunk>,
) -> ClaimCheck {
    guard(assess(
        verifier,
        sentence_index,
        sentence,
        offsets,
        sources,
        chunks,
    ))
}

pub fn guard(mut check: ClaimCheck) -> ClaimCheck {
    if !check.unmatched.is_empty() && check.verdict == Verdict::Supported {
        check.verdict = Verdict::Partial;
    }
    check
}

pub fn assess(
    verifier: &dyn Verifier,
    sentence_index: usize,
    sentence: &str,
    offsets: (usize, usize),
    sources: &[Source],
    chunks: &HashMap<String, Chunk>,
) -> ClaimCheck {
    let cited = citations(sentence);
    let claim = strip_citations(sentence);
    let exact = match quoted_code(&claim) {
        Some(code) => code_line(code, sources, chunks, &cited),
        None => verbatim(&claim, sources, chunks, &cited),
    };
    if let Some(evidence) = exact {
        return ClaimCheck {
            sentence_index,
            sentence: claim,
            start: offsets.0,
            end: offsets.1,
            verdict: if cited.is_empty() {
                Verdict::Partial
            } else {
                Verdict::Supported
            },
            cited,
            score: 1.0,
            evidence: vec![evidence],
            unmatched: Vec::new(),
        };
    }
    let mut candidates = premises(sources, chunks, &cited);
    candidates.sort_by(|a, b| {
        lexical_overlap(&claim, &b.text).total_cmp(&lexical_overlap(&claim, &a.text))
    });
    candidates.truncate(PREMISES);
    let texts: Vec<String> = candidates.iter().map(|p| p.text.clone()).collect();
    let scores = if texts.is_empty() {
        Vec::new()
    } else {
        verifier.entailment(&claim, &texts).unwrap_or_default()
    };
    let t = thresholds(verifier.id());
    let mut ranked: Vec<(f32, &Premise)> = scores.iter().copied().zip(candidates.iter()).collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let best = ranked.first().map_or(0.0, |r| r.0);
    let mut verdict = if best >= t.supported {
        Verdict::Supported
    } else if best >= t.partial {
        Verdict::Partial
    } else {
        Verdict::Unsupported
    };
    if verdict != Verdict::Supported && !texts.is_empty() {
        let parts = clauses(&claim);
        if parts.len() > 1 {
            let held = parts
                .iter()
                .filter(|part| {
                    verifier
                        .entailment(part, &texts)
                        .unwrap_or_default()
                        .into_iter()
                        .any(|s| s >= t.supported)
                })
                .count();
            if held == parts.len() {
                verdict = Verdict::Supported;
            } else if held > 0 {
                verdict = Verdict::Partial;
            }
        }
    }
    let support: Vec<&str> = ranked
        .iter()
        .filter(|(s, _)| *s >= t.partial)
        .map(|(_, p)| p.text.as_str())
        .collect();
    let scope = cited_text(sources, chunks, &cited);
    let unmatched = unmatched(&claim, &support.join("\n"), &scope);
    if cited.is_empty() && verdict == Verdict::Supported {
        verdict = Verdict::Partial;
    }
    let evidence = ranked
        .iter()
        .filter(|(s, _)| *s >= t.partial)
        .take(2)
        .map(|(score, p)| EvidenceSpan {
            source_tag: p.tag.clone(),
            document_id: p.document_id.clone(),
            revision: p.revision,
            start: p.start,
            end: p.end,
            text: p.text.clone(),
            score: *score,
        })
        .collect();
    ClaimCheck {
        sentence_index,
        sentence: claim,
        start: offsets.0,
        end: offsets.1,
        cited,
        verdict,
        score: best,
        evidence,
        unmatched,
    }
}

fn quoted_code(claim: &str) -> Option<&str> {
    claim
        .strip_prefix('`')?
        .strip_suffix('`')
        .filter(|code| !code.trim().is_empty() && !code.contains('`'))
}

fn code_line(
    code: &str,
    sources: &[Source],
    chunks: &HashMap<String, Chunk>,
    cited: &[String],
) -> Option<EvidenceSpan> {
    let wanted = collapse(code);
    sources
        .iter()
        .filter(|s| cited.is_empty() || cited.contains(&s.tag))
        .flat_map(|s| {
            s.chunk_ids
                .iter()
                .filter_map(|id| chunks.get(id))
                .map(move |c| (s, c))
        })
        .find_map(|(source, chunk)| {
            let mut offset = 0;
            chunk.text.split('\n').find_map(|line| {
                let at = offset;
                offset += line.len() + 1;
                (collapse(line) == wanted).then(|| {
                    let map = CharMap::new(&chunk.text);
                    let lead = line.len() - line.trim_start().len();
                    let start = map.to_char(at + lead);
                    EvidenceSpan {
                        source_tag: source.tag.clone(),
                        document_id: chunk.document_id.clone(),
                        revision: chunk.revision,
                        start: chunk.start + start,
                        end: chunk.start + start + line.trim().chars().count(),
                        text: line.trim().to_string(),
                        score: 1.0,
                    }
                })
            })
        })
}

fn locate(wanted: &str, text: &str) -> Option<(usize, usize)> {
    let mut collapsed = String::with_capacity(text.len());
    let mut origin = Vec::with_capacity(text.len());
    let mut gap = false;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() {
            gap = !collapsed.is_empty();
            continue;
        }
        if gap {
            collapsed.push(' ');
            origin.push(i);
            gap = false;
        }
        collapsed.push(c);
        origin.extend(std::iter::repeat_n(i, c.len_utf8()));
    }
    collapsed.match_indices(wanted).find_map(|(at, _)| {
        let opens = collapsed[..at]
            .trim_end()
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let last = origin[at + wanted.len() - 1];
        opens.then(|| {
            (
                origin[at],
                last + text[last..].chars().next().map_or(1, char::len_utf8),
            )
        })
    })
}

fn verbatim(
    claim: &str,
    sources: &[Source],
    chunks: &HashMap<String, Chunk>,
    cited: &[String],
) -> Option<EvidenceSpan> {
    let wanted = collapse(claim);
    if cited.is_empty()
        || wanted.starts_with(char::is_lowercase)
        || wanted.split(' ').count() < MIN_VERBATIM_WORDS
    {
        return None;
    }
    sources
        .iter()
        .filter(|s| cited.contains(&s.tag))
        .flat_map(|s| {
            s.chunk_ids
                .iter()
                .filter_map(|id| chunks.get(id))
                .map(move |c| (s, c))
        })
        .find_map(|(source, chunk)| {
            let (start, end) = locate(&wanted, &prose_text(&chunk.text))?;
            let map = CharMap::new(&chunk.text);
            Some(EvidenceSpan {
                source_tag: source.tag.clone(),
                document_id: chunk.document_id.clone(),
                revision: chunk.revision,
                start: chunk.start + map.to_char(start),
                end: chunk.start + map.to_char(end),
                text: chunk.text[start..end].to_string(),
                score: 1.0,
            })
        })
}

fn cited_text(sources: &[Source], chunks: &HashMap<String, Chunk>, cited: &[String]) -> String {
    sources
        .iter()
        .filter(|s| cited.is_empty() || cited.contains(&s.tag))
        .flat_map(|s| s.chunk_ids.iter().filter_map(|id| chunks.get(id)))
        .map(|c| c.text.to_lowercase())
        .collect::<Vec<_>>()
        .join("\n")
}

fn glued(text: &str, start: usize, end: usize) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let side = |near: Option<char>, far: Option<char>| match near {
        Some('-') => far.is_some_and(word),
        Some(c) => word(c) || c == '/',
        None => false,
    };
    let mut before = text[..start].chars().rev();
    let mut after = text[end..].chars();
    side(before.next(), before.next()) || side(after.next(), after.next())
}

fn enumerator(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].trim_end();
    text[end..].trim_end().trim_end_matches('.').is_empty()
        && (before.is_empty() || before.ends_with(['.', '!', '?', ':']))
}

fn numbers(text: &str) -> HashSet<String> {
    let mut out: HashSet<String> = NUMBER
        .find_iter(text)
        .filter(|m| !glued(text, m.start(), m.end()) && !enumerator(text, m.start(), m.end()))
        .map(|m| m.as_str().replace(',', ""))
        .collect();
    out.extend(WORD.find_iter(text).filter_map(|w| {
        NUMBER_WORDS
            .iter()
            .position(|n| w.as_str().eq_ignore_ascii_case(n))
            .map(|i| i.to_string())
    }));
    out
}

fn is_name(word: &str, sentence_start: bool) -> bool {
    let first_upper = word.starts_with(|c: char| c.is_ascii_uppercase());
    let inner_upper = word.chars().skip(1).any(|c| c.is_ascii_uppercase());
    word.contains('_')
        || word.contains("::")
        || inner_upper
        || word.chars().any(|c| c.is_ascii_digit())
        || (first_upper && word.len() > 1 && !sentence_start)
}

fn names(claim: &str) -> Vec<&str> {
    WORD.find_iter(claim)
        .filter(|m| {
            let before = claim[..m.start()].trim_end();
            let sentence_start =
                before.is_empty() || before.ends_with(['.', '!', '?', ':', '"', '\u{201c}', '(']);
            is_name(m.as_str(), sentence_start)
        })
        .map(|m| m.as_str())
        .collect()
}

pub fn unmatched(claim: &str, support: &str, scope: &str) -> Vec<String> {
    let known = numbers(support);
    let mut missing: Vec<String> = numbers(claim)
        .into_iter()
        .filter(|n| !known.contains(n))
        .collect();
    missing.sort();
    for name in names(claim) {
        if !scope.contains(&name.to_lowercase()) && !missing.iter().any(|m| m == name) {
            missing.push(name.to_string());
        }
    }
    missing
}

static CLAUSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i);\s+|,\s+(?:and|but|while|whereas|although|so)\s+").expect("clause regex")
});

pub fn clauses(claim: &str) -> Vec<String> {
    let parts: Vec<String> = CLAUSE
        .split(claim.trim_end_matches(['.', '!', '?']))
        .map(|p| p.trim().to_string())
        .filter(|p| p.split_whitespace().count() >= 4)
        .collect();
    if parts.len() > 1 { parts } else { Vec::new() }
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn stem(word: String) -> String {
    if let Some(root) = word.strip_suffix("ies").filter(|root| root.len() >= 3) {
        return format!("{root}y");
    }
    ["ing", "ed", "s"]
        .iter()
        .find_map(|suffix| word.strip_suffix(suffix).filter(|root| root.len() >= 3))
        .map(str::to_string)
        .unwrap_or(word)
}

fn stems(text: &str) -> HashSet<String> {
    content_words(text).into_iter().map(stem).collect()
}

fn stem_overlap(query: &HashSet<String>, sentence: &str) -> f32 {
    if query.is_empty() {
        return 0.0;
    }
    query.intersection(&stems(sentence)).count() as f32 / query.len() as f32
}

fn is_complete_sentence(sentence: &str) -> bool {
    let opens = sentence
        .chars()
        .next()
        .is_some_and(|c| c.is_uppercase() || c.is_ascii_digit() || "\"'“‘(`*_".contains(c));
    let closes = sentence
        .trim_end_matches(['"', '\'', ')', '’', '”', '*', '_'])
        .ends_with(['.', '!']);
    opens && closes && sentence.matches('`').count().is_multiple_of(2)
}

struct Candidate {
    score: f32,
    source: usize,
    at: usize,
    text: String,
    code: bool,
}

fn prose_candidates(query: &HashSet<String>, si: usize, source: &Source) -> Vec<Candidate> {
    let code = code_block_ranges(&source.text);
    let prose = prose_text(&source.text);
    let mut out = Vec::new();
    for (s, e) in prose_sentence_ranges(&source.text) {
        if code.iter().any(|&(a, b)| s < b && e > a) {
            continue;
        }
        let sentence = collapse(&prose[s..e])
            .trim_start_matches(['-', '*', '+', '>', ' '])
            .to_string();
        let words = sentence.split_whitespace().count();
        if !(5..=60).contains(&words) || !is_complete_sentence(&sentence) {
            continue;
        }
        out.push(Candidate {
            score: stem_overlap(query, &sentence),
            source: si,
            at: s,
            text: sentence,
            code: false,
        });
    }
    out
}

fn identifier_terms(text: &str) -> HashSet<String> {
    let mut spaced = String::with_capacity(text.len() * 2);
    let mut previous = ' ';
    for c in text.chars() {
        if c == '_' {
            spaced.push(' ');
        } else {
            if c.is_uppercase() && previous.is_lowercase() {
                spaced.push(' ');
            }
            spaced.push(c);
        }
        previous = c;
    }
    let expanded: Vec<&str> = spaced
        .split(|c: char| !c.is_alphanumeric())
        .map(|w| {
            ABBREVIATIONS
                .iter()
                .find(|(short, _)| short.eq_ignore_ascii_case(w))
                .map_or(w, |(_, long)| long)
        })
        .collect();
    stems(&expanded.join(" "))
}

fn overlap(query: &HashSet<String>, terms: &HashSet<String>) -> f32 {
    if query.is_empty() {
        return 0.0;
    }
    query.intersection(terms).count() as f32 / query.len() as f32
}

fn looks_like_code(line: &str) -> bool {
    line.contains([';', '{', '}'])
        || ["=>", "->", "::", "#[", "!("]
            .iter()
            .any(|m| line.contains(m))
        || FIELD.is_match(line)
}

fn quotable(line: &str, fenced: bool) -> bool {
    (MIN_CODE_LINE..=MAX_CODE_LINE).contains(&line.len())
        && !line.contains('`')
        && !line.starts_with("//")
        && !line.starts_with("{{#")
        && !line.ends_with(['(', '['])
        && WORD.is_match(line)
        && line
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|t| !t.is_empty())
            .count()
            >= 2
        && if fenced {
            !line.starts_with(['`', '~', '$'])
        } else {
            !line.starts_with(['-', '*', '>', '|', '#']) || line.starts_with("#[")
        }
        && (fenced || looks_like_code(line))
}

fn code_candidates(query: &HashSet<String>, si: usize, source: &Source) -> Vec<Candidate> {
    let fenced = code_block_ranges(&source.text);
    let mut out = Vec::new();
    let mut comment: Vec<&str> = Vec::new();
    let mut offset = 0;
    for line in source.text.split('\n') {
        let at = offset;
        offset += line.len() + 1;
        let trimmed = line.trim();
        if let Some(text) = trimmed.strip_prefix("//") {
            comment.push(text.trim_start_matches(['/', '!']));
            continue;
        }
        let context = std::mem::take(&mut comment);
        let in_fence = fenced.iter().any(|&(a, b)| at >= a && at < b);
        if !quotable(trimmed, in_fence) {
            continue;
        }
        let own = identifier_terms(trimmed);
        if overlap(query, &own) == 0.0 {
            continue;
        }
        let terms: HashSet<String> = own
            .into_iter()
            .chain(identifier_terms(&context.join(" ")))
            .collect();
        out.push(Candidate {
            score: overlap(query, &terms),
            source: si,
            at,
            text: format!("`{trimmed}`"),
            code: true,
        });
    }
    out
}

pub fn extractive_answer(query: &str, sources: &[Source]) -> String {
    let query = stems(query);
    let mut scored: Vec<Candidate> = sources
        .iter()
        .enumerate()
        .flat_map(|(si, source)| {
            let mut found = prose_candidates(&query, si, source);
            found.extend(code_candidates(&query, si, source));
            found
        })
        .map(|mut c| {
            c.score -= c.source as f32 * 0.02;
            c
        })
        .filter(|c| c.score >= if c.code { CODE_MIN } else { PROSE_MIN })
        .collect();
    scored.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut chosen: Vec<Candidate> = Vec::new();
    for candidate in scored {
        let code_taken = chosen.iter().any(|c| c.code);
        if chosen.len() == 3 || (candidate.code && code_taken) {
            continue;
        }
        chosen.push(candidate);
    }
    if chosen.is_empty() {
        return crate::answer::REFUSAL.to_string();
    }
    chosen.sort_by_key(|c| (c.source, c.at));
    let mut answer = String::new();
    for (i, c) in chosen.iter().enumerate() {
        if i > 0 {
            answer.push(if c.code || chosen[i - 1].code {
                '\n'
            } else {
                ' '
            });
        }
        answer.push_str(&format!(
            "{} [{}]",
            c.text.trim_end(),
            sources[c.source].tag
        ));
    }
    answer
}

pub fn verified_text(answer: &str, claims: &[ClaimCheck]) -> String {
    let chars: Vec<char> = answer.chars().collect();
    let slice = |a: usize, b: usize| -> String {
        let (a, b) = (a.min(chars.len()), b.min(chars.len()));
        chars[a..b.max(a)].iter().collect()
    };
    let mut kept: Vec<&ClaimCheck> = claims
        .iter()
        .filter(|c| c.verdict == Verdict::Supported)
        .collect();
    kept.sort_by_key(|c| c.start);
    let mut out = String::new();
    let mut previous_end = None;
    for claim in kept {
        if let Some(end) = previous_end {
            let between = slice(end, claim.start);
            out.push_str(if between.contains("\n\n") {
                "\n\n"
            } else if between.contains('\n') {
                "\n"
            } else {
                " "
            });
        }
        out.push_str(slice(claim.start, claim.end).trim());
        previous_end = Some(claim.end);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(start: usize, end: usize, verdict: Verdict) -> ClaimCheck {
        ClaimCheck {
            sentence_index: 0,
            sentence: String::new(),
            start,
            end,
            cited: vec![],
            verdict,
            score: 0.0,
            evidence: vec![],
            unmatched: vec![],
        }
    }

    #[test]
    fn verified_text_keeps_only_supported_sentences_and_their_layout() {
        let answer = "One is true. [S1] Two is a guess. Three is true.\n\n- Four is true. [S2]";
        let at = |s: &str| answer.find(s).unwrap_or_default();
        let claims = vec![
            claim(0, at(" Two"), Verdict::Supported),
            claim(at("Two"), at(" Three"), Verdict::Partial),
            claim(at("Three"), at("\n\n"), Verdict::Supported),
            claim(at("- Four"), answer.len(), Verdict::Supported),
        ];
        assert_eq!(
            verified_text(answer, &claims),
            "One is true. [S1] Three is true.\n\n- Four is true. [S2]"
        );
        assert_eq!(verified_text(answer, &claims[1..2]), "");
    }

    #[test]
    fn trailing_tags_belong_to_the_previous_sentence() {
        let answer =
            "Each value has an owner. [S1] Values are dropped at scope end. [S1][S2] Done [S3].";
        let sentences: Vec<&str> = answer_sentences(answer)
            .into_iter()
            .map(|(s, e)| &answer[s..e])
            .collect();
        assert_eq!(
            sentences,
            [
                "Each value has an owner. [S1]",
                "Values are dropped at scope end. [S1][S2]",
                "Done [S3]."
            ]
        );
    }
    use lumen_models::LexicalVerifier;

    fn source(tag: &str, chunk_id: &str, text: &str) -> (Source, Chunk) {
        let chunk = Chunk {
            id: chunk_id.into(),
            index_id: "i".into(),
            document_id: "d".into(),
            revision: 1,
            ordinal: 0,
            start: 100,
            end: 100 + text.chars().count(),
            heading_path: vec![],
            text: text.into(),
            tokens: 10,
        };
        let src = Source {
            tag: tag.into(),
            document_id: "d".into(),
            revision: 1,
            chunk_ids: vec![chunk_id.into()],
            start: chunk.start,
            end: chunk.end,
            text: text.into(),
            tokens: 10,
            score: 1.0,
        };
        (src, chunk)
    }

    #[test]
    fn swapped_number_is_not_supported() {
        let (s, c) = source(
            "S1",
            "c1",
            "By default the connection pool keeps 16 idle connections open per host.",
        );
        let chunks = HashMap::from([("c1".to_string(), c)]);
        let claim = "By default the connection pool keeps 8 idle connections open per host [S1].";
        let check = check(&LexicalVerifier, 0, claim, (0, 10), &[s], &chunks);
        assert_eq!(check.verdict, Verdict::Partial);
        assert_eq!(check.unmatched, ["8"]);
    }

    #[test]
    fn swapped_name_is_not_supported() {
        let (s, c) = source(
            "S1",
            "c1",
            "The scheduler in Tokio runs each spawned task on a worker thread pool.",
        );
        let chunks = HashMap::from([("c1".to_string(), c)]);
        let claim = "The scheduler in Rayon runs each spawned task on a worker thread pool [S1].";
        let check = check(&LexicalVerifier, 0, claim, (0, 10), &[s], &chunks);
        assert_eq!(check.verdict, Verdict::Partial);
        assert_eq!(check.unmatched, ["Rayon"]);
    }

    #[test]
    fn salient_tokens_tolerate_paraphrase() {
        let support =
            "The pool keeps two idle connections; see HashMap::new and max_idle in Tokio.";
        assert!(
            unmatched(
                "Tokio keeps 2 idle connections.",
                support,
                &support.to_lowercase()
            )
            .is_empty()
        );
        assert!(
            unmatched(
                "It uses HashMap::new with max_idle set.",
                support,
                &support.to_lowercase()
            )
            .is_empty()
        );
        assert!(unmatched("Each value has an owner.", "Every value has one owner.", "").is_empty());
        assert_eq!(
            unmatched("It costs 1,000 credits.", "It costs 1000 credits.", ""),
            Vec::<String>::new()
        );
        assert_eq!(
            unmatched("Use u64 here.", "Use u32 here.", "use u32 here."),
            ["u64"]
        );
    }

    #[test]
    fn guard_downgrades_only_supported_claims_with_unmatched_tokens() {
        let claim = |verdict, unmatched: &[&str]| ClaimCheck {
            sentence_index: 0,
            sentence: String::new(),
            start: 0,
            end: 0,
            cited: Vec::new(),
            verdict,
            score: 0.9,
            evidence: Vec::new(),
            unmatched: unmatched.iter().map(|s| s.to_string()).collect(),
        };
        assert_eq!(
            guard(claim(Verdict::Supported, &["12"])).verdict,
            Verdict::Partial
        );
        assert_eq!(
            guard(claim(Verdict::Supported, &[])).verdict,
            Verdict::Supported
        );
        assert_eq!(
            guard(claim(Verdict::Unsupported, &["Rayon"])).verdict,
            Verdict::Unsupported
        );
    }

    #[test]
    fn paths_and_list_markers_are_not_quantities() {
        let scope = "see listings/ch12-an-io-project/listing-12-03/poem.txt";
        assert!(unmatched("Run listing-12-03 first.", "Run it first.", scope).is_empty());
        assert!(unmatched("A review is requested. 1.", "A review is requested.", "").is_empty());
        assert_eq!(
            unmatched("The cap is -5 and 12.", "The cap is -5 and 8.", ""),
            ["12"]
        );
    }

    #[test]
    fn parses_and_strips_citations() {
        assert_eq!(citations("Rust has owners [S1][S3]."), ["S1", "S3"]);
        assert_eq!(
            strip_citations("Rust has owners [S1][S3]."),
            "Rust has owners ."
        );
    }

    #[test]
    fn supported_claim_points_at_exact_sentence() {
        let (s, c) = source(
            "S1",
            "c1",
            "Intro text here. Each value in Rust has an owner variable. Other words follow.",
        );
        let chunks = HashMap::from([("c1".to_string(), c)]);
        let check = check(
            &LexicalVerifier,
            0,
            "Each value in Rust has an owner [S1].",
            (0, 10),
            &[s],
            &chunks,
        );
        assert_eq!(check.verdict, Verdict::Supported);
        let ev = &check.evidence[0];
        assert_eq!(ev.text, "Each value in Rust has an owner variable.");
        assert_eq!(ev.start, 100 + 17);
    }

    #[test]
    fn unrelated_claim_is_unsupported() {
        let (s, c) = source("S1", "c1", "Each value in Rust has an owner variable.");
        let chunks = HashMap::from([("c1".to_string(), c)]);
        let check = check(
            &LexicalVerifier,
            0,
            "Bananas grow in tropical climates [S1].",
            (0, 10),
            &[s],
            &chunks,
        );
        assert_eq!(check.verdict, Verdict::Unsupported);
        assert!(check.evidence.is_empty());
    }

    #[test]
    fn splits_conjoined_clauses_but_keeps_short_ones_whole() {
        assert_eq!(
            clauses("Each value has one owner, and the value is dropped at scope end."),
            [
                "Each value has one owner",
                "the value is dropped at scope end"
            ]
        );
        assert!(clauses("Values, and owners.").is_empty());
    }

    #[test]
    fn half_supported_conjunction_is_partial() {
        let (s, c) = source(
            "S1",
            "c1",
            "Each value in Rust has an owner variable. Other words follow here today.",
        );
        let chunks = HashMap::from([("c1".to_string(), c)]);
        let check = check(
            &LexicalVerifier,
            0,
            "Each value in Rust has an owner variable, and bananas grow in tropical climates [S1].",
            (0, 10),
            &[s],
            &chunks,
        );
        assert_eq!(check.verdict, Verdict::Partial);
    }

    #[test]
    fn extractive_answer_cites_sources() {
        let (s, _) = source(
            "S2",
            "c1",
            "Ownership is a set of rules that govern how a Rust program manages memory. Unrelated sentence about cats and dogs here.",
        );
        let answer = extractive_answer("What is ownership in Rust?", &[s]);
        assert!(answer.starts_with("Ownership is a set of rules"));
        assert!(answer.ends_with("[S2]"));
    }

    #[test]
    fn extractive_answer_drops_list_markers() {
        let (s, _) = source(
            "S1",
            "c1",
            "Rules:\n\n- When the owner goes out of scope, the value will be dropped.",
        );
        let answer = extractive_answer("What happens when the owner goes out of scope?", &[s]);
        assert!(answer.starts_with("When the owner"), "{answer}");
    }

    #[test]
    fn extractive_answer_matches_word_forms() {
        let (first, _) = source(
            "S1",
            "c1",
            "For reading lines from a file, you can loop over the file object.",
        );
        let (second, _) = source(
            "S2",
            "c2",
            "Arguments are taken from a file given on the command line.",
        );
        let answer = extractive_answer("How do I read a file line by line?", &[first, second]);
        assert!(answer.starts_with("For reading lines"), "{answer}");
    }

    #[test]
    fn extractive_answer_quotes_whole_prose_sentences_only() {
        let (s, _) = source(
            "S1",
            "c1",
            "```console\n$ cargo build faster check\n   Compiling hello v0.1.0 faster\n```\n\nWhy is cargo check faster? Often, `cargo check` is much faster than\n`cargo build` because it skips producing an executable.\n\nThis command checks your code faster:\n",
        );
        let answer = extractive_answer("Why is cargo check faster than cargo build?", &[s]);
        assert_eq!(
            answer,
            "Often, `cargo check` is much faster than `cargo build` because it skips producing an executable. [S1]"
        );
    }

    #[test]
    fn extractive_answer_skips_code_from_a_chunk_that_starts_inside_a_block() {
        let (s, _) = source(
            "S1",
            "c1",
            "// statements. let x = &vec![()][0]; // index past the end of the vec.\n}\n```\n\nIndexing past the end of a vec makes the program panic.",
        );
        let answer = extractive_answer("What happens when I index past the end of a Vec?", &[s]);
        assert_eq!(
            answer,
            "Indexing past the end of a vec makes the program panic. [S1]"
        );
    }

    #[test]
    fn extractive_answer_quotes_doc_comments_in_source_code() {
        let (s, _) = source(
            "S1",
            "c1",
            "    /// Override the maximum size of a single incoming line.\n    ///\n    /// Lines longer than this are\n    /// dropped and logged rather than buffered.\n    pub fn with_max_line_length(mut self, max: usize) -> Self {",
        );
        let answer = extractive_answer(
            "What happens to incoming lines that are longer than the maximum?",
            &[s],
        );
        assert_eq!(
            answer,
            "Override the maximum size of a single incoming line. [S1] Lines longer than this are dropped and logged rather than buffered. [S1]\n`pub fn with_max_line_length(mut self, max: usize) -> Self {` [S1]"
        );
    }

    const CACHE: &str = "```rust\nlet config = CacheConfig {\n    // Upper bound on cached entries.\n    max_entries: 512,\n    ttl: None,\n};\n```";

    #[test]
    fn extractive_answer_quotes_a_whole_code_line() {
        let (s, _) = source("S1", "c1", CACHE);
        let answer = extractive_answer("What is the maximum number of cache entries?", &[s]);
        assert_eq!(answer, "`max_entries: 512,` [S1]");
    }

    #[test]
    fn book_include_directives_are_not_quoted() {
        let text = "```rust\n{{#include ../listings/ch11-writing-automated-tests/listing-11-01/output.txt}}\n```";
        let (s, _) = source("S1", "c1", text);
        let answer = extractive_answer(
            "What does the output of listing 11-01 show for automated tests?",
            &[s],
        );
        assert!(!answer.contains("{{#"), "{answer}");
    }

    #[test]
    fn exact_code_quote_is_supported_at_its_line() {
        let (s, c) = source("S1", "c1", CACHE);
        let chunks = HashMap::from([(c.id.clone(), c)]);
        let check = assess(
            &LexicalVerifier,
            0,
            "`max_entries:  512,` [S1]",
            (0, 25),
            &[s],
            &chunks,
        );
        assert_eq!(check.verdict, Verdict::Supported);
        let span = &check.evidence[0];
        assert_eq!(span.text, "max_entries: 512,");
        let at = CACHE.find("max_entries").unwrap();
        assert_eq!((span.start, span.end), (100 + at, 100 + at + 17));
    }

    #[test]
    fn altered_code_quote_is_not_taken_as_exact() {
        let (s, c) = source("S1", "c1", CACHE);
        let chunks = HashMap::from([(c.id.clone(), c)]);
        let check = assess(
            &LexicalVerifier,
            0,
            "`max_entries: 1024,` [S1]",
            (0, 25),
            &[s],
            &chunks,
        );
        assert_ne!(check.score, 1.0);
    }

    const WRAPPED: &str = "Intro.
    pub partition: Option<String>,
    /// Maximum number of responses retained by the cache.
    /// Lines longer than this are
    /// dropped and logged rather than buffered.
It is false that the cache is shared across threads.";

    fn exact(sentence: &str) -> ClaimCheck {
        let (s, c) = source("S1", "c1", WRAPPED);
        let chunks = HashMap::from([(c.id.clone(), c)]);
        assess(&LexicalVerifier, 0, sentence, (0, 0), &[s], &chunks)
    }

    #[test]
    fn verbatim_sentence_is_supported_at_its_span_across_wrapped_comment_lines() {
        let check =
            exact("Lines longer than this are dropped and logged rather than buffered. [S1]");
        assert_eq!(check.verdict, Verdict::Supported);
        assert_eq!(check.score, 1.0);
        let span = &check.evidence[0];
        let at = WRAPPED.find("Lines").unwrap();
        let end = WRAPPED.find("buffered.").unwrap() + "buffered.".len();
        assert_eq!((span.start, span.end), (100 + at, 100 + end));
    }

    #[test]
    fn verbatim_doc_comment_after_a_field_is_exact() {
        let check = exact("Maximum number of responses retained by the cache. [S1]");
        assert_eq!(
            check.evidence[0].text,
            "Maximum number of responses retained by the cache."
        );
    }

    #[test]
    fn verbatim_tail_of_a_sentence_is_not_taken_as_exact() {
        let check = exact("the cache is shared across threads. [S1]");
        assert!(
            check
                .evidence
                .iter()
                .all(|e| e.text.starts_with("It is false"))
        );
    }

    #[test]
    fn uncited_verbatim_sentence_is_never_supported() {
        let check = exact("Lines longer than this are dropped and logged rather than buffered.");
        assert_ne!(check.verdict, Verdict::Supported);
    }

    #[test]
    fn plural_ies_matches_singular_y() {
        assert_eq!(stem("libraries".into()), "library");
        assert_eq!(stem("entries".into()), "entry");
    }
}
