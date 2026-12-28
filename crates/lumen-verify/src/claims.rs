use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use lumen_core::events::{ClaimCheck, ClaimStatus, Contradiction, EvidenceSpan};
use lumen_core::pack::Source;
use lumen_core::text::{
    CharMap, code_block_ranges, content_words, is_content_word, lexical_overlap,
    prose_sentence_ranges, prose_text, sentence_ranges, words,
};
use lumen_core::traits::{Tuning, Verifier};
use lumen_core::types::{Chunk, Verdict};
use lumen_core::{Error, Result};
use regex::Regex;

use crate::margin;

pub const REFUSAL: &str = "I cannot answer this from the indexed documents.";

static CITATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[(S\d+)\]").expect("citation regex"));
static CITATION_GAP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*\[S\d+\]").expect("citation gap regex"));
static ENUMERATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(\d{1,2}|[a-z])[.)]\s*$").expect("enumerator regex"));
static LIST_MARK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{1,2}|[a-z])[.)]\s+").expect("list mark regex"));
static LEADING_TAGS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*\[S\d+\])+").expect("leading tags regex"));

static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d+(?:[.,_]\d+)*").expect("number regex"));
static WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*").expect("word regex")
});

static FIELD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z_][a-z0-9_]*: \S.*,$").expect("field regex"));

const PREMISES: usize = 3;
const WINDOWS: usize = 2;
const WINDOW_CHARS: usize = 600;
const WINDOW_BELOW: f32 = 0.75;
const CHUNK_CHARS: usize = 1500;
const MAX_CHUNKS: usize = 16;
const CHUNKS_KEPT: usize = 2;
const COVER_SENTENCES: usize = 4;
const COVER_GAIN: f32 = 0.1;
const EVIDENCE_SPANS: usize = 2;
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
const CONSISTENCY_OVERLAP: f32 = 0.6;
const NEGATION_OVERLAP: f32 = 0.8;
const SWAP_MIN_WORDS: usize = 5;
const NEGATION_MIN_WORDS: usize = 4;
const NEGATIONS: [&str; 7] = ["not", "no", "never", "cannot", "without", "none", "nothing"];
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
    let mut item: Option<usize> = None;
    for (s, e) in sentence_ranges(answer) {
        let lead = LEADING_TAGS.find(&answer[s..e]).map_or(0, |m| m.end());
        if ENUMERATOR.is_match(&answer[s..e]) {
            item = Some(item.unwrap_or(s));
            continue;
        }
        match out.last_mut() {
            Some(prev)
                if item.is_none()
                    && (open_quote(&answer[prev.0..prev.1])
                        || !has_words(&answer[s + lead..e])) =>
            {
                prev.1 = e;
            }
            Some(prev) if item.is_none() && lead > 0 => {
                prev.1 = s + lead;
                let rest =
                    s + lead + answer[s + lead..e].len() - answer[s + lead..e].trim_start().len();
                if rest < e {
                    out.push((rest, e));
                }
            }
            _ => out.push((item.take().unwrap_or(s), e)),
        }
    }
    if let Some(start) = item {
        out.push((start, answer.trim_end().len()));
    }
    out
}

fn open_quote(text: &str) -> bool {
    text.matches('"').count() % 2 == 1
}

fn has_words(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric)
}

pub fn strip_citations(sentence: &str) -> String {
    let text = CITATION_GAP.replace_all(sentence, "");
    LIST_MARK
        .replace(text.trim_start(), "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub struct Thresholds {
    pub supported: f32,
    pub partial: f32,
}

pub fn thresholds(verifier_id: &str, tuning: Option<Tuning>) -> Thresholds {
    if let Some(t) = tuning {
        Thresholds {
            supported: t.supported,
            partial: t.partial,
        }
    } else if verifier_id == "lexical" {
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

#[derive(Clone)]
struct Premise {
    tag: String,
    document_id: String,
    revision: u32,
    start: usize,
    end: usize,
    text: String,
    parts: Vec<(usize, usize, String)>,
}

impl Premise {
    fn quotes(&self) -> Vec<(usize, usize, &str)> {
        if self.parts.is_empty() {
            return vec![(self.start, self.end, self.text.as_str())];
        }
        self.parts
            .iter()
            .map(|(start, end, text)| (*start, *end, text.as_str()))
            .collect()
    }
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
                    parts: Vec::new(),
                });
            }
        }
    }
    out
}

fn windows(premises: &[Premise]) -> Vec<Premise> {
    let mut out = Vec::new();
    for (i, first) in premises.iter().enumerate() {
        let mut window = first.clone();
        for next in &premises[i + 1..] {
            let adjacent = next.tag == first.tag
                && next.document_id == first.document_id
                && next.start >= window.end;
            if !adjacent || window.text.len() + next.text.len() >= WINDOW_CHARS {
                break;
            }
            window.text = format!("{} {}", window.text, next.text);
            window.end = next.end;
            out.push(window.clone());
        }
    }
    out
}

fn chunks(premises: &[Premise]) -> Vec<Premise> {
    let mut out = Vec::new();
    let mut from = 0;
    while from < premises.len() {
        let first = &premises[from];
        let to = premises[from..]
            .iter()
            .position(|p| p.tag != first.tag || p.document_id != first.document_id)
            .map_or(premises.len(), |n| from + n);
        out.extend(spans(&premises[from..to]));
        from = to;
    }
    out
}

fn spans(run: &[Premise]) -> Vec<Premise> {
    let mut out = Vec::new();
    let mut start = 0;
    loop {
        let mut chunk = run[start].clone();
        let mut end = start + 1;
        let mut stride = None;
        while end < run.len() && chunk.text.len() + 1 + run[end].text.len() <= CHUNK_CHARS {
            if stride.is_none() && chunk.text.len() >= CHUNK_CHARS / 2 {
                stride = Some(end);
            }
            chunk.text = format!("{} {}", chunk.text, run[end].text);
            chunk.end = run[end].end;
            end += 1;
        }
        out.push(chunk);
        if end >= run.len() {
            return out;
        }
        start = stride.unwrap_or(end);
    }
}

fn read_whole(
    verifier: &dyn Verifier,
    claim: &str,
    all: &[Premise],
    candidates: &[Premise],
) -> Result<Vec<(f32, Premise)>> {
    let fresh: Vec<Premise> = chunks(all)
        .into_iter()
        .filter(|c| {
            !candidates
                .iter()
                .any(|p| p.tag == c.tag && p.start == c.start && p.end == c.end)
        })
        .collect();
    let read = closest(claim, fresh, MAX_CHUNKS);
    let mut ranked: Vec<(f32, Premise)> = entail(verifier, claim, &read)?
        .into_iter()
        .zip(read)
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    ranked.truncate(CHUNKS_KEPT);
    Ok(ranked)
}

fn closest(claim: &str, premises: Vec<Premise>, n: usize) -> Vec<Premise> {
    let mut ranked: Vec<(f32, Premise)> = premises
        .into_iter()
        .map(|p| (lexical_overlap(claim, &p.text), p))
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    ranked.into_iter().take(n).map(|(_, p)| p).collect()
}

fn cover_words(text: &str) -> HashSet<String> {
    words(text)
        .filter(|w| is_content_word(w) || w.chars().all(|c| c.is_numeric()))
        .map(|w| {
            let mut root = stem(w);
            if root.len() > 3 && root.ends_with('e') {
                root.pop();
            }
            ABBREVIATIONS
                .iter()
                .find(|(_, long)| long.strip_suffix('e').unwrap_or(long) == root)
                .map_or(root, |(short, _)| short.to_string())
        })
        .collect()
}

pub struct Profile {
    pub novel_number: bool,
    pub novel_mass: f32,
}

pub fn profile(
    claim: &str,
    sources: &[Source],
    chunks: &HashMap<String, Chunk>,
    tags: &[String],
) -> Profile {
    let sentences: Vec<HashSet<String>> = premises(sources, chunks, tags)
        .iter()
        .map(|p| cover_words(&p.text))
        .collect();
    let found: HashSet<&str> = sentences.iter().flatten().map(String::as_str).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for word in sentences.iter().flatten() {
        *counts.entry(word).or_default() += 1;
    }
    let total = sentences.len() as f32;
    let (mut mass, mut missing) = (0.0_f32, 0.0_f32);
    let mut novel_number = false;
    for word in cover_words(claim) {
        let seen = counts.get(word.as_str()).copied().unwrap_or(0) as f32;
        let weight = ((total + 1.0) / (seen + 1.0)).ln() + 1.0;
        mass += weight;
        if !found.contains(word.as_str()) {
            missing += weight;
            novel_number |= word.chars().all(|c| c.is_numeric());
        }
    }
    Profile {
        novel_number,
        novel_mass: if mass > 0.0 { missing / mass } else { 0.0 },
    }
}

fn cover(claim: &str, all: &[Premise]) -> Option<Premise> {
    let sentences: Vec<HashSet<String>> = all.iter().map(|p| cover_words(&p.text)).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for word in sentences.iter().flatten() {
        *counts.entry(word).or_default() += 1;
    }
    let total = sentences.len() as f32;
    let mut wanted: Vec<(String, f32)> = cover_words(claim)
        .into_iter()
        .map(|w| {
            let found = counts.get(w.as_str()).copied().unwrap_or(0) as f32;
            let weight = ((total + 1.0) / (found + 1.0)).ln() + 1.0;
            (w, weight)
        })
        .collect();
    wanted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut best: Option<(f32, Vec<usize>)> = None;
    let mut from = 0;
    while from < all.len() {
        let first = &all[from];
        let to = all[from..]
            .iter()
            .position(|p| p.tag != first.tag || p.document_id != first.document_id)
            .map_or(all.len(), |n| from + n);
        let (covered, chosen) = greedy(&wanted, &sentences[from..to]);
        if !chosen.is_empty() && best.as_ref().is_none_or(|(most, _)| covered > *most) {
            best = Some((covered, chosen.into_iter().map(|i| from + i).collect()));
        }
        from = to;
    }
    let (_, chosen) = best?;
    let parts: Vec<(usize, usize, String)> = chosen
        .iter()
        .map(|&i| (all[i].start, all[i].end, all[i].text.clone()))
        .collect();
    let mut premise = all[*chosen.first()?].clone();
    premise.end = all[*chosen.last()?].end;
    premise.text = parts
        .iter()
        .map(|(_, _, text)| text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    premise.parts = parts;
    Some(premise)
}

fn greedy(wanted: &[(String, f32)], sentences: &[HashSet<String>]) -> (f32, Vec<usize>) {
    let mut left: Vec<&(String, f32)> = wanted.iter().collect();
    let mut chosen: Vec<usize> = Vec::new();
    let mut covered = 0.0;
    while chosen.len() < COVER_SENTENCES {
        let remaining: f32 = left.iter().map(|(_, weight)| weight).sum();
        let mut next = (0.0, 0);
        for (i, sentence) in sentences.iter().enumerate() {
            let gain: f32 = left
                .iter()
                .filter(|(word, _)| sentence.contains(word))
                .map(|(_, weight)| weight)
                .sum();
            if gain > next.0 && !chosen.contains(&i) {
                next = (gain, i);
            }
        }
        let (gain, i) = next;
        if gain <= 0.0 || gain < COVER_GAIN * remaining {
            break;
        }
        covered += gain;
        chosen.push(i);
        left.retain(|(word, _)| !sentences[i].contains(word));
    }
    chosen.sort_unstable();
    (covered, chosen)
}

fn scored(verifier: &dyn Verifier, claim: &str, texts: &[String]) -> Result<Vec<f32>> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let scores = verifier.entailment(claim, texts)?;
    if scores.len() != texts.len() || scores.iter().any(|s| !s.is_finite()) {
        return Err(Error::Model(format!(
            "verifier '{}' returned {} usable scores for {} premises",
            verifier.id(),
            scores.iter().filter(|s| s.is_finite()).count(),
            texts.len()
        )));
    }
    Ok(scores)
}

fn entail(verifier: &dyn Verifier, claim: &str, premises: &[Premise]) -> Result<Vec<f32>> {
    let texts: Vec<String> = premises.iter().map(|p| p.text.clone()).collect();
    scored(verifier, claim, &texts)
}

#[derive(Clone, Copy)]
pub struct Evidence<'a> {
    pub question: &'a str,
    pub sources: &'a [Source],
    pub chunks: &'a HashMap<String, Chunk>,
}

pub fn check(
    verifier: &dyn Verifier,
    sentence_index: usize,
    sentence: &str,
    offsets: (usize, usize),
    evidence: Evidence,
    staged: bool,
) -> Result<ClaimCheck> {
    let conflict = staged
        .then(|| {
            contradiction(
                sentence_index,
                sentence,
                offsets,
                evidence.sources,
                evidence.chunks,
            )
        })
        .flatten();
    match conflict {
        Some(found) => Ok(found),
        None => assess(verifier, sentence_index, sentence, offsets, evidence).map(guard),
    }
}

pub fn guard(mut check: ClaimCheck) -> ClaimCheck {
    if check.status != Some(ClaimStatus::Quoted)
        && let Some(evidence) = check.evidence.first()
    {
        let claim = tokens(&check.sentence);
        let found = tokens(&evidence.text);
        let swap = (check.verdict == Verdict::Supported)
            .then(|| swapped(&claim, &found))
            .flatten();
        let flip = flipped(&claim, &found);
        if swap.is_some() || flip {
            if let Some(word) = &swap {
                check.contradictions.push(if is_number_token(word) {
                    Contradiction::Number
                } else {
                    Contradiction::Entity
                });
            }
            if flip {
                check.contradictions.push(Contradiction::Negation);
            }
            if let Some(word) =
                swap.filter(|w| !check.unmatched.iter().any(|u| u.eq_ignore_ascii_case(w)))
            {
                check.unmatched.push(word);
            }
            check.verdict = Verdict::Unsupported;
            check.status = Some(ClaimStatus::Contradicted);
            return check;
        }
    }
    if !check.unmatched.is_empty() && check.verdict == Verdict::Supported {
        check.verdict = Verdict::Partial;
    }
    check.status = Some(match (check.verdict, check.status) {
        (Verdict::Supported, Some(ClaimStatus::Quoted)) => ClaimStatus::Quoted,
        (Verdict::Supported, _) => ClaimStatus::Entailed,
        (Verdict::Partial, _) => ClaimStatus::Partial,
        (Verdict::Unsupported, _) => ClaimStatus::Unsupported,
    });
    check
}

pub fn mark_stale(mut check: ClaimCheck, stale: &[String]) -> ClaimCheck {
    let settled = matches!(
        check.status,
        Some(ClaimStatus::Unsupported | ClaimStatus::Contradicted)
    );
    if !settled
        && check
            .evidence
            .iter()
            .any(|e| stale.contains(&e.document_id))
    {
        check.status = Some(ClaimStatus::Stale);
    }
    check
}

pub(crate) fn tokens(text: &str) -> Vec<String> {
    text.replace('\u{2019}', "'")
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '_')
        .map(|w| w.trim_matches(['_', '\'']))
        .filter(|w| !w.is_empty())
        .flat_map(|w| match w {
            "cannot" | "can't" => vec!["can", "not"],
            "won't" => vec!["will", "not"],
            _ => match w.strip_suffix("n't") {
                Some(base) => vec![base, "not"],
                None => vec![w],
            },
        })
        .map(str::to_string)
        .collect()
}

fn is_negation(word: &str) -> bool {
    NEGATIONS.contains(&word)
}

fn negated(text: &str) -> bool {
    tokens(text).iter().any(|w| is_negation(w))
}

fn swappable(word: &str) -> bool {
    (is_content_word(word) || is_number_token(word)) && !is_negation(word)
}

fn swapped(claim: &[String], evidence: &[String]) -> Option<String> {
    if claim.len() < SWAP_MIN_WORDS || evidence.windows(claim.len()).any(|span| span == claim) {
        return None;
    }
    evidence.windows(claim.len()).find_map(|span| {
        let mut diffs = claim
            .iter()
            .zip(span)
            .enumerate()
            .filter(|(_, (said, found))| said != found);
        let (at, (said, found)) = diffs.next()?;
        let replaced = at > 0
            && diffs.next().is_none()
            && swappable(said)
            && swappable(found)
            && stem(said.clone()) != stem(found.clone())
            && (is_number_token(said)
                || is_number_token(found)
                || (!said.starts_with(found.as_str()) && !found.starts_with(said.as_str())));
        replaced.then(|| said.clone())
    })
}

pub(crate) fn flipped(claim: &[String], evidence: &[String]) -> bool {
    let claim = match claim.split_first() {
        Some((first, rest)) if first == "yes" || first == "no" => rest,
        _ => claim,
    };
    let bare: Vec<&String> = claim.iter().filter(|w| !is_negation(w)).collect();
    if bare.len() < NEGATION_MIN_WORDS {
        return false;
    }
    let negates = bare.len() != claim.len();
    let kept: Vec<usize> = (0..evidence.len())
        .filter(|&i| !is_negation(&evidence[i]))
        .collect();
    kept.windows(bare.len()).any(|at| {
        at.iter().zip(&bare).all(|(&i, word)| evidence[i] == **word)
            && evidence[at[0]..=at[at.len() - 1]]
                .iter()
                .any(|w| is_negation(w))
                != negates
    })
}

pub fn contradiction(
    sentence_index: usize,
    sentence: &str,
    offsets: (usize, usize),
    sources: &[Source],
    chunks: &HashMap<String, Chunk>,
) -> Option<ClaimCheck> {
    contradiction_cited(
        sentence_index,
        &strip_citations(sentence),
        offsets,
        sources,
        chunks,
        citations(sentence),
    )
}

pub fn contradiction_cited(
    sentence_index: usize,
    claim: &str,
    offsets: (usize, usize),
    sources: &[Source],
    chunks: &HashMap<String, Chunk>,
    cited: Vec<String>,
) -> Option<ClaimCheck> {
    let claim = claim.to_string();
    let premise = premises(sources, chunks, &cited)
        .into_iter()
        .max_by(|a, b| {
            lexical_overlap(&claim, &a.text).total_cmp(&lexical_overlap(&claim, &b.text))
        })?;
    let overlap = lexical_overlap(&claim, &premise.text);
    let claimed = numbers(&claim);
    let stated = numbers(&premise.text);
    let in_scope = numbers(&cited_text(sources, chunks, &cited));
    let shape = |n: &String| n.matches('.').count();
    let mut conflicts: Vec<String> = claimed
        .iter()
        .filter(|n| {
            !in_scope.contains(*n)
                && stated
                    .iter()
                    .any(|s| !claimed.contains(s) && shape(s) == shape(n))
        })
        .cloned()
        .collect();
    conflicts.sort();
    let values = overlap >= CONSISTENCY_OVERLAP && !conflicts.is_empty();
    let negation = overlap >= NEGATION_OVERLAP && negated(&claim) != negated(&premise.text);
    let mut contradictions = Vec::new();
    if values {
        contradictions.push(Contradiction::Number);
    }
    if negation {
        contradictions.push(Contradiction::Negation);
    }
    (values || negation).then(|| ClaimCheck {
        sentence_index,
        sentence: claim,
        start: offsets.0,
        end: offsets.1,
        cited,
        verdict: Verdict::Unsupported,
        score: 0.0,
        evidence: vec![EvidenceSpan {
            source_tag: premise.tag,
            document_id: premise.document_id,
            revision: premise.revision,
            start: premise.start,
            end: premise.end,
            text: premise.text,
            score: 0.0,
        }],
        unmatched: conflicts,
        status: Some(ClaimStatus::Contradicted),
        answer_span: None,
        clause_decided: false,
        contradictions,
    })
}

pub fn assess(
    verifier: &dyn Verifier,
    sentence_index: usize,
    sentence: &str,
    offsets: (usize, usize),
    evidence: Evidence,
) -> Result<ClaimCheck> {
    assess_cited(
        verifier,
        sentence_index,
        &strip_citations(sentence),
        offsets,
        evidence,
        citations(sentence),
    )
}

pub fn assess_cited(
    verifier: &dyn Verifier,
    sentence_index: usize,
    claim: &str,
    offsets: (usize, usize),
    evidence: Evidence,
    mut cited: Vec<String>,
) -> Result<ClaimCheck> {
    let Evidence {
        question,
        sources,
        chunks,
    } = evidence;
    let claim = claim.to_string();
    let exact = match quoted_code(&claim) {
        Some(code) => code_line(code, sources, chunks, &cited),
        None => verbatim(&claim, sources, chunks, &cited),
    };
    if let Some(evidence) = exact {
        if cited.is_empty() {
            cited.push(evidence.source_tag.clone());
        }
        return Ok(ClaimCheck {
            sentence_index,
            sentence: claim,
            start: offsets.0,
            end: offsets.1,
            verdict: Verdict::Supported,
            cited,
            score: 1.0,
            evidence: vec![evidence],
            unmatched: Vec::new(),
            status: Some(ClaimStatus::Quoted),
            answer_span: None,
            clause_decided: false,
            contradictions: Vec::new(),
        });
    }
    let t = thresholds(verifier.id(), verifier.tuning());
    let all = premises(sources, chunks, &cited);
    let mut candidates = closest(&claim, all.clone(), PREMISES);
    let mut scores = entail(verifier, &claim, &candidates)?;
    let spread = candidates
        .first()
        .is_some_and(|p| lexical_overlap(&claim, &p.text) < WINDOW_BELOW);
    if spread && scores.iter().all(|s| *s < t.supported) {
        let joined = closest(&claim, windows(&all), WINDOWS);
        scores.extend(entail(verifier, &claim, &joined)?);
        candidates.extend(joined);
    }
    let decisive = t.supported + margin::for_backend(verifier.id(), verifier.tuning());
    if spread && scores.iter().all(|s| *s < decisive) {
        for (score, chunk) in read_whole(verifier, &claim, &all, &candidates)? {
            scores.push(score);
            candidates.push(chunk);
        }
        if let Some(joined) =
            cover(&claim, &all).filter(|c| candidates.iter().all(|p| p.text != c.text))
        {
            scores.extend(entail(verifier, &claim, std::slice::from_ref(&joined))?);
            candidates.push(joined);
        }
    }
    if scores.iter().all(|s| *s < t.supported) {
        in_context(
            verifier,
            question,
            &claim,
            &candidates,
            &mut scores,
            t.partial,
        )?;
    }
    let texts: Vec<String> = candidates.iter().map(|p| p.text.clone()).collect();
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
    let mut score = best;
    let mut held: Option<Vec<(f32, usize)>> = None;
    if verdict != Verdict::Supported && !texts.is_empty() {
        let parts = clauses(&claim);
        if parts.len() > 1 {
            let bests: Vec<(f32, usize)> = parts
                .iter()
                .map(|part| best_premise(verifier, part, &texts))
                .collect::<Result<_>>()?;
            let holding: Vec<(f32, usize)> = bests
                .iter()
                .copied()
                .filter(|(s, _)| *s >= t.supported)
                .collect();
            if !holding.is_empty() {
                verdict = if holding.len() == parts.len() {
                    Verdict::Supported
                } else {
                    Verdict::Partial
                };
                score = bests.iter().map(|b| b.0).fold(f32::INFINITY, f32::min);
                held = Some(holding);
            }
        }
    }
    let clause_decided = held.is_some();
    let chosen: Vec<(f32, &Premise)> = match held {
        Some(mut holding) => {
            holding.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            holding
                .into_iter()
                .map(|(s, i)| (s, &candidates[i]))
                .collect()
        }
        None => ranked
            .iter()
            .copied()
            .filter(|(s, _)| *s >= t.partial)
            .collect(),
    };
    let support: Vec<&str> = chosen.iter().map(|(_, p)| p.text.as_str()).collect();
    if cited.is_empty() && verdict == Verdict::Supported {
        cited.extend(chosen.first().map(|(_, p)| p.tag.clone()));
    }
    let scope = cited_text(sources, chunks, &cited);
    let unmatched = unmatched(&claim, &support.join("\n"), &scope, question);
    let mut spans: Vec<(&str, usize, usize)> = Vec::new();
    let mut evidence: Vec<EvidenceSpan> = Vec::new();
    for (score, premise) in &chosen {
        if evidence.len() >= EVIDENCE_SPANS {
            break;
        }
        for (start, end, text) in premise.quotes() {
            let span = (premise.tag.as_str(), start, end);
            if spans.contains(&span) {
                continue;
            }
            spans.push(span);
            evidence.push(EvidenceSpan {
                source_tag: premise.tag.clone(),
                document_id: premise.document_id.clone(),
                revision: premise.revision,
                start,
                end,
                text: text.to_string(),
                score: *score,
            });
        }
    }
    Ok(ClaimCheck {
        sentence_index,
        sentence: claim,
        start: offsets.0,
        end: offsets.1,
        cited,
        verdict,
        score,
        evidence,
        unmatched,
        status: None,
        answer_span: None,
        clause_decided,
        contradictions: Vec::new(),
    })
}

fn best_premise(verifier: &dyn Verifier, claim: &str, texts: &[String]) -> Result<(f32, usize)> {
    Ok(scored(verifier, claim, texts)?
        .into_iter()
        .enumerate()
        .fold(
            (0.0, 0),
            |found, (i, s)| if s > found.0 { (s, i) } else { found },
        ))
}

fn in_context(
    verifier: &dyn Verifier,
    question: &str,
    claim: &str,
    premises: &[Premise],
    scores: &mut [f32],
    floor: f32,
) -> Result<()> {
    let question = collapse(question);
    if question.is_empty() || premises.is_empty() {
        return Ok(());
    }
    let alone = scored(verifier, claim, std::slice::from_ref(&question))?;
    if alone.first().is_none_or(|s| *s >= floor) {
        return Ok(());
    }
    let texts: Vec<String> = premises
        .iter()
        .map(|p| format!("{question} {}", p.text))
        .collect();
    let lifted = scored(verifier, claim, &texts)?;
    for (score, with_question) in scores.iter_mut().zip(lifted) {
        *score = score.max(with_question);
    }
    Ok(())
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
        let mut after = collapsed[at + wanted.len()..].chars();
        let closes = match after.next() {
            None => true,
            Some(c) if c.is_alphanumeric() => false,
            Some(c) if ".,:/-".contains(c) && wanted.ends_with(char::is_alphanumeric) => {
                after.next().is_none_or(|d| !d.is_alphanumeric())
            }
            Some(_) => true,
        };
        let last = origin[at + wanted.len() - 1];
        (opens && closes).then(|| {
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

pub fn is_number_token(token: &str) -> bool {
    let digits = token.chars().any(|c| c.is_ascii_digit())
        && token
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '_'));
    digits || NUMBER_WORDS.contains(&token.to_lowercase().as_str())
}

fn numbers(text: &str) -> HashSet<String> {
    let mut out: HashSet<String> = NUMBER
        .find_iter(text)
        .filter(|m| !glued(text, m.start(), m.end()) && !enumerator(text, m.start(), m.end()))
        .map(|m| m.as_str().replace([',', '_'], ""))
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

fn mentioned(name: &str, text: &str) -> bool {
    let name = name.to_lowercase();
    if text.contains(&name) {
        return true;
    }
    let words: HashSet<&str> = text
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .collect();
    name.contains("::") && name.split("::").all(|part| words.contains(part))
}

pub fn unmatched(claim: &str, support: &str, scope: &str, question: &str) -> Vec<String> {
    let known = numbers(support);
    let claimed = numbers(claim);
    let lower = claim.to_lowercase();
    let nothing_else = known.iter().all(|n| claimed.contains(n))
        && names(support)
            .iter()
            .all(|n| lower.contains(&n.to_lowercase()));
    let asked = if nothing_else {
        question.to_lowercase()
    } else {
        String::new()
    };
    let asked_numbers = numbers(&asked);
    let mut missing: Vec<String> = claimed
        .into_iter()
        .filter(|n| !known.contains(n) && !asked_numbers.contains(n))
        .collect();
    missing.sort();
    for name in names(claim) {
        let matched = mentioned(name, scope) || mentioned(name, &asked);
        if !matched && !missing.iter().any(|m| m == name) {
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
        let repeated = chosen.iter().any(|c| same_words(&c.text, &candidate.text));
        if chosen.len() == 3 || (candidate.code && code_taken) || repeated {
            continue;
        }
        chosen.push(candidate);
    }
    if chosen.is_empty() {
        return REFUSAL.to_string();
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

fn same_words(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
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

pub fn judged(claims: &[ClaimCheck], partial: bool) -> Vec<&ClaimCheck> {
    let supported = |c: &&ClaimCheck| c.verdict == Verdict::Supported;
    if partial && claims.iter().any(|c| supported(&c)) {
        claims.iter().filter(supported).collect()
    } else {
        claims.iter().collect()
    }
}

pub fn coverage(claims: &[&ClaimCheck]) -> Option<f32> {
    (!claims.is_empty())
        .then(|| claims.iter().map(|c| c.verdict.weight()).sum::<f32>() / claims.len() as f32)
}

pub fn dropped(claims: &[ClaimCheck]) -> Vec<usize> {
    let mut out: Vec<usize> = claims
        .iter()
        .filter(|c| c.verdict != Verdict::Supported)
        .map(|c| c.sentence_index)
        .collect();
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(
        verifier: &dyn Verifier,
        sentence_index: usize,
        sentence: &str,
        offsets: (usize, usize),
        evidence: Evidence,
        staged: bool,
    ) -> ClaimCheck {
        super::check(
            verifier,
            sentence_index,
            sentence,
            offsets,
            evidence,
            staged,
        )
        .unwrap()
    }

    fn assess(
        verifier: &dyn Verifier,
        sentence_index: usize,
        sentence: &str,
        offsets: (usize, usize),
        evidence: Evidence,
    ) -> ClaimCheck {
        super::assess(verifier, sentence_index, sentence, offsets, evidence).unwrap()
    }

    #[test]
    fn thresholds_read_a_backend_record_and_keep_registry_values() {
        let registry = thresholds("nli-deberta-v3-xsmall", None);
        assert_eq!((registry.supported, registry.partial), (0.5, 0.2));
        let lexical = thresholds("lexical", None);
        assert_eq!((lexical.supported, lexical.partial), (0.6, 0.35));
        let tuning = Tuning {
            supported: 0.7,
            partial: 0.3,
            margin: 0.05,
        };
        let record = thresholds("minicheck-roberta-large", Some(tuning));
        assert_eq!((record.supported, record.partial), (0.7, 0.3));
    }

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
            status: None,
            answer_span: None,
            clause_decided: false,
            contradictions: Vec::new(),
        }
    }

    fn evidence_of(text: &str) -> (Vec<Source>, HashMap<String, Chunk>) {
        let end = text.chars().count();
        let source = Source {
            tag: "p1".into(),
            document_id: "p1".into(),
            revision: 1,
            chunk_ids: vec!["p1".into()],
            start: 0,
            end,
            text: text.into(),
            tokens: 0,
            score: 1.0,
        };
        let chunk = Chunk {
            id: "p1".into(),
            index_id: "verify".into(),
            document_id: "p1".into(),
            revision: 1,
            ordinal: 0,
            start: 0,
            end,
            heading_path: vec![],
            text: text.into(),
            tokens: 0,
        };
        (vec![source], HashMap::from([("p1".to_string(), chunk)]))
    }

    #[test]
    fn a_claim_whose_words_all_occur_in_the_evidence_has_no_novelty() {
        let (sources, chunks) = evidence_of(
            "The gateway retries failed requests three times. The timeout for each request is 30 seconds.",
        );
        let seen = profile(
            "The gateway retries failed requests with a timeout of 30 seconds.",
            &sources,
            &chunks,
            &[],
        );
        assert!(!seen.novel_number);
        assert!(seen.novel_mass < 0.2, "{}", seen.novel_mass);
    }

    #[test]
    fn a_number_the_evidence_lacks_is_novel_and_adds_mass() {
        let (sources, chunks) = evidence_of(
            "The gateway retries failed requests three times. The timeout for each request is 30 seconds.",
        );
        let plain = profile(
            "The timeout for each request is 30 seconds.",
            &sources,
            &chunks,
            &[],
        );
        let wrong = profile(
            "The timeout for each request is 45 seconds.",
            &sources,
            &chunks,
            &[],
        );
        assert!(!plain.novel_number);
        assert!(wrong.novel_number);
        assert!(wrong.novel_mass > plain.novel_mass);
    }

    #[test]
    fn a_claim_about_other_things_is_mostly_novel() {
        let (sources, chunks) = evidence_of("The gateway retries failed requests three times.");
        let seen = profile(
            "Kubernetes schedules containers onto nodes.",
            &sources,
            &chunks,
            &[],
        );
        assert!(seen.novel_mass > 0.9, "{}", seen.novel_mass);
    }

    #[test]
    fn a_claim_resting_on_a_stale_document_is_marked_stale() {
        let claim = |status| ClaimCheck {
            sentence_index: 0,
            sentence: "Timeouts are 30 s.".into(),
            start: 0,
            end: 18,
            cited: vec!["S1".into()],
            verdict: Verdict::Supported,
            score: 0.9,
            evidence: vec![EvidenceSpan {
                source_tag: "S1".into(),
                document_id: "old".into(),
                revision: 1,
                start: 0,
                end: 18,
                text: "Timeouts are 30 s.".into(),
                score: 0.9,
            }],
            unmatched: vec![],
            status: Some(status),
            answer_span: None,
            clause_decided: false,
            contradictions: Vec::new(),
        };
        let stale = ["old".to_string()];
        assert_eq!(
            mark_stale(claim(ClaimStatus::Quoted), &stale).status,
            Some(ClaimStatus::Stale)
        );
        assert_eq!(
            mark_stale(claim(ClaimStatus::Quoted), &[]).status,
            Some(ClaimStatus::Quoted)
        );
        assert_eq!(
            mark_stale(claim(ClaimStatus::Contradicted), &stale).status,
            Some(ClaimStatus::Contradicted)
        );
    }

    #[test]
    fn partial_judges_only_the_supported_sentences() {
        let claims = vec![
            claim(0, 10, Verdict::Supported),
            ClaimCheck {
                sentence_index: 1,
                ..claim(11, 20, Verdict::Unsupported)
            },
            ClaimCheck {
                sentence_index: 2,
                ..claim(21, 30, Verdict::Partial)
            },
        ];
        assert_eq!(coverage(&judged(&claims, false)), Some(0.5));
        assert_eq!(coverage(&judged(&claims, true)), Some(1.0));
        assert_eq!(dropped(&claims), [1, 2]);
    }

    #[test]
    fn partial_keeps_every_sentence_when_none_is_supported() {
        let claims = vec![
            claim(0, 10, Verdict::Unsupported),
            claim(11, 20, Verdict::Partial),
        ];
        assert_eq!(judged(&claims, true).len(), 2);
        assert_eq!(coverage(&judged(&claims, true)), Some(0.25));
        assert_eq!(coverage(&[]), None);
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

    #[test]
    fn quoted_sentences_and_bare_trailing_tags_stay_in_one_claim() {
        let answer = "It prints \"Connected. You are signed in.\" [S6]. Then it exits [S1].";
        let sentences: Vec<&str> = answer_sentences(answer)
            .into_iter()
            .map(|(s, e)| &answer[s..e])
            .collect();
        assert_eq!(
            sentences,
            [
                "It prints \"Connected. You are signed in.\" [S6].",
                "Then it exits [S1]."
            ]
        );
    }

    #[test]
    fn list_numbers_join_the_item_they_open() {
        let answer = "The two modes are:\n1. Borrow by reference [S1].\n2. Move by value [S1].\nBoth apply to closures [S2].";
        let sentences: Vec<&str> = answer_sentences(answer)
            .into_iter()
            .map(|(s, e)| &answer[s..e])
            .collect();
        assert_eq!(
            sentences,
            [
                "The two modes are:",
                "1. Borrow by reference [S1].",
                "2. Move by value [S1].",
                "Both apply to closures [S2]."
            ]
        );
        assert_eq!(strip_citations(sentences[2]), "Move by value.");
        assert_eq!(strip_citations("3 threads run [S1]."), "3 threads run.");
    }
    use lumen_core::lexical::LexicalVerifier;

    fn ev<'a>(sources: &'a [Source], chunks: &'a HashMap<String, Chunk>) -> Evidence<'a> {
        Evidence {
            question: "",
            sources,
            chunks,
        }
    }

    struct JoinedOnly;

    struct FirstSentence(std::sync::Mutex<Vec<String>>);

    impl Verifier for FirstSentence {
        fn id(&self) -> &str {
            "first-sentence"
        }

        fn entailment(&self, claim: &str, premises: &[String]) -> lumen_core::Result<Vec<f32>> {
            self.0.lock().unwrap().extend(premises.iter().cloned());
            let first = claim.split(' ').next().unwrap_or_default();
            Ok(premises
                .iter()
                .map(|p| {
                    if first == "Tokio" && p.starts_with(first) && !p.contains(". ") {
                        0.99
                    } else {
                        0.1
                    }
                })
                .collect())
        }
    }

    fn premise(start: usize, text: &str) -> Premise {
        Premise {
            tag: "S1".into(),
            document_id: "d".into(),
            revision: 1,
            start,
            end: start + text.len(),
            text: text.into(),
            parts: Vec::new(),
        }
    }

    #[test]
    fn the_whole_document_is_read_only_when_no_sentence_is_decisive_or_close() {
        let filler: String = (0..20)
            .map(|i| format!(" Filler line {i} adds nothing."))
            .collect();
        let text = format!(
            "Tokio spawns tasks on worker threads inside its runtime.{filler} Rayon splits loops across cores."
        );
        let (s, c) = source("S1", "c1", &text);
        let chunks = HashMap::from([("c1".to_string(), c)]);
        let read = |claim: &str| {
            let verifier = FirstSentence(std::sync::Mutex::new(Vec::new()));
            check(
                &verifier,
                0,
                claim,
                (0, 10),
                ev(std::slice::from_ref(&s), &chunks),
                false,
            );
            verifier.0.into_inner().unwrap()
        };
        let whole = |premises: &[String]| premises.iter().any(|p| p.len() > WINDOW_CHARS);
        let decisive = read("Tokio spawns tasks on threads in a runtime [S1].");
        assert!(!decisive.is_empty());
        assert!(!whole(&decisive), "{decisive:?}");
        let close = read("Rayon spawns tasks on worker threads inside its runtime [S1].");
        assert!(!close.is_empty());
        assert!(!whole(&close), "{close:?}");
        let spread = read("Rayon handles loops while Tokio handles tasks [S1].");
        assert!(whole(&spread), "{spread:?}");
    }

    #[test]
    fn the_cover_premise_joins_distant_sentences_of_one_document() {
        let mut premises: Vec<Premise> = [
            "The harbour opened in 1901.",
            "Fishing boats left daily.",
            "Lund managed the harbour for nine years.",
            "A ferry service to Norway began later.",
        ]
        .iter()
        .enumerate()
        .map(|(i, text)| premise(i * 100, text))
        .collect();
        let mut other = premise(0, "A ferry sank.");
        other.document_id = "e".into();
        premises.push(other);
        let joined = cover(
            "Lund ran a ferry from the harbour opened in 1901.",
            &premises,
        )
        .unwrap();
        assert_eq!(
            joined.text,
            concat!(
                "The harbour opened in 1901. Lund managed the harbour for nine years. ",
                "A ferry service to Norway began later."
            )
        );
        let starts: Vec<usize> = joined.quotes().iter().map(|q| q.0).collect();
        assert_eq!(starts, [0, 200, 300]);
        assert!(cover("Zebras graze.", &premises).is_none());
    }

    #[test]
    fn chunks_cover_each_document_with_overlap() {
        let sentence = "x".repeat(299);
        let run: Vec<Premise> = (0..12).map(|i| premise(i * 300, &sentence)).collect();
        let mut other = premise(0, "A sentence from another document.");
        other.document_id = "e".into();
        let mut premises = run.clone();
        premises.push(other);
        let read = chunks(&premises);
        let (first, last) = (&read[0], &read[read.len() - 2]);
        assert_eq!(first.start, 0);
        assert_eq!(last.end, run[11].end);
        assert!(read.iter().all(|c| c.text.len() <= CHUNK_CHARS));
        for pair in read[..read.len() - 1].windows(2) {
            assert!(pair[1].start < pair[0].end);
            assert!(pair[1].start > pair[0].start);
        }
        assert_eq!(read[read.len() - 1].document_id, "e");
    }

    impl Verifier for JoinedOnly {
        fn id(&self) -> &str {
            "joined-only"
        }

        fn entailment(&self, _claim: &str, premises: &[String]) -> lumen_core::Result<Vec<f32>> {
            Ok(premises
                .iter()
                .map(|p| if p.contains(". ") { 1.0 } else { 0.0 })
                .collect())
        }
    }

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
        let check = check(
            &LexicalVerifier,
            0,
            claim,
            (0, 10),
            ev(&[s], &chunks),
            false,
        );
        assert_eq!(check.verdict, Verdict::Unsupported);
        assert_eq!(check.contradictions, vec![Contradiction::Number]);
    }

    #[test]
    fn underscore_digit_separators_match_written_numbers() {
        let support = "pub const DEFAULT_TTL_MS: u64 = 300_000;";
        assert!(
            unmatched(
                "The default TTL is 300,000 ms.",
                support,
                &support.to_lowercase(),
                ""
            )
            .is_empty()
        );
        assert_eq!(
            unmatched(
                "The default TTL is 30,000 ms.",
                support,
                &support.to_lowercase(),
                ""
            ),
            ["30000"]
        );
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
        let check = check(
            &LexicalVerifier,
            0,
            claim,
            (0, 10),
            ev(&[s], &chunks),
            false,
        );
        assert_eq!(check.verdict, Verdict::Unsupported);
        assert_eq!(check.status, Some(ClaimStatus::Contradicted));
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
                &support.to_lowercase(),
                ""
            )
            .is_empty()
        );
        assert!(
            unmatched(
                "It uses HashMap::new with max_idle set.",
                support,
                &support.to_lowercase(),
                ""
            )
            .is_empty()
        );
        assert!(
            unmatched(
                "Each value has an owner.",
                "Every value has one owner.",
                "",
                ""
            )
            .is_empty()
        );
        assert_eq!(
            unmatched("It costs 1,000 credits.", "It costs 1000 credits.", "", ""),
            Vec::<String>::new()
        );
        assert_eq!(
            unmatched("Use u64 here.", "Use u32 here.", "use u32 here.", ""),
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
            status: None,
            answer_span: None,
            clause_decided: false,
            contradictions: Vec::new(),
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

    fn guarded(sentence: &str, evidence: &str, verdict: Verdict) -> ClaimCheck {
        guard(ClaimCheck {
            sentence: sentence.into(),
            evidence: vec![EvidenceSpan {
                source_tag: "S1".into(),
                document_id: "d".into(),
                revision: 1,
                start: 0,
                end: evidence.chars().count(),
                text: evidence.into(),
                score: 0.9,
            }],
            ..claim(0, 0, verdict)
        })
    }

    #[test]
    fn a_one_word_swap_contradicts_the_evidence() {
        let result = guarded(
            "Ownership rules govern how a Rust program manages memory.",
            "Ownership rules govern how a Rust program manages threads.",
            Verdict::Supported,
        );
        assert_eq!(result.verdict, Verdict::Unsupported);
        assert_eq!(result.status, Some(ClaimStatus::Contradicted));
        assert_eq!(result.unmatched, ["memory"]);
    }

    #[test]
    fn word_forms_openers_and_cut_tokens_are_not_swaps() {
        let supported = |sentence: &str, evidence: &str| {
            guarded(sentence, evidence, Verdict::Supported).status == Some(ClaimStatus::Entailed)
        };
        assert!(supported(
            "Each value is dropped when its owner goes out of scope.",
            "Each value is dropping when its owner goes out of scope."
        ));
        assert!(supported(
            "Furthermore the value is dropped at the end of scope.",
            "Instead the value is dropped at the end of scope."
        ));
        assert!(supported(
            "Builds write artifacts into the target folder by default.",
            "Builds write artifacts into the target_dir folder by default."
        ));
        assert!(supported(
            "The value is dropped at the end of scope.",
            "Then the value is dropped at the end of scope here."
        ));
    }

    #[test]
    fn a_dropped_or_added_negation_contradicts_the_evidence() {
        let flipped = |sentence: &str, evidence: &str| {
            guarded(sentence, evidence, Verdict::Partial).status == Some(ClaimStatus::Contradicted)
        };
        assert!(flipped(
            "The cache is shared across threads.",
            "The cache is not shared across threads."
        ));
        assert!(flipped(
            "The cache is shared across threads.",
            "The cache isn\u{2019}t shared across threads."
        ));
        assert!(flipped(
            "The cache is never shared across threads.",
            "The cache is shared across threads."
        ));
        assert!(!flipped(
            "No, the cache is not shared across threads.",
            "The cache is not shared across threads."
        ));
        assert!(!flipped(
            "The cache is shared across threads.",
            "The cache is shared across threads, not processes."
        ));
    }

    #[test]
    fn quoted_claims_are_not_rechecked() {
        let mut quoted = guarded(
            "The cache is shared across threads.",
            "The cache is not shared across threads.",
            Verdict::Supported,
        );
        quoted.status = Some(ClaimStatus::Quoted);
        quoted.verdict = Verdict::Supported;
        assert_eq!(guard(quoted).status, Some(ClaimStatus::Quoted));
    }

    #[test]
    fn negation_words_with_curly_apostrophes_are_found() {
        assert!(negated("It doesn\u{2019}t block."));
        assert!(!negated("It blocks."));
    }

    #[test]
    fn paths_and_list_markers_are_not_quantities() {
        let scope = "see listings/ch12-an-io-project/listing-12-03/poem.txt";
        assert!(unmatched("Run listing-12-03 first.", "Run it first.", scope, "").is_empty());
        assert!(
            unmatched(
                "A review is requested. 1.",
                "A review is requested.",
                "",
                ""
            )
            .is_empty()
        );
        assert_eq!(
            unmatched("The cap is -5 and 12.", "The cap is -5 and 8.", "", ""),
            ["12"]
        );
    }

    #[test]
    fn parses_and_strips_citations() {
        assert_eq!(citations("Rust has owners [S1][S3]."), ["S1", "S3"]);
        assert_eq!(
            strip_citations("Rust has owners [S1][S3]."),
            "Rust has owners."
        );
        assert_eq!(
            strip_citations("[S2] Rust [S1] has owners"),
            "Rust has owners"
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
            ev(&[s], &chunks),
            false,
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
            ev(&[s], &chunks),
            false,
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
    fn claim_spanning_adjacent_sentences_is_checked_against_them_together() {
        let (s, c) = source(
            "S1",
            "c1",
            "Tokio spawns tasks on worker threads. Rayon splits loops across cores. Unrelated words follow here.",
        );
        let chunks = HashMap::from([("c1".to_string(), c)]);
        let check = check(
            &LexicalVerifier,
            0,
            "Tokio spawns tasks on worker threads while Rayon splits loops across cores [S1].",
            (0, 10),
            ev(&[s], &chunks),
            false,
        );
        assert_eq!(check.verdict, Verdict::Supported);
        assert_eq!(
            check.evidence[0].text,
            "Tokio spawns tasks on worker threads. Rayon splits loops across cores."
        );
        assert_eq!(check.evidence[0].start, 100);
    }

    #[test]
    fn windows_are_tried_only_when_no_sentence_covers_the_claim() {
        let text = "Tokio spawns tasks on worker threads inside its runtime. Rayon splits loops across cores.";
        let (s, c) = source("S1", "c1", text);
        let chunks = HashMap::from([("c1".to_string(), c)]);
        let verdict = |claim: &str| {
            check(
                &JoinedOnly,
                0,
                claim,
                (0, 10),
                ev(std::slice::from_ref(&s), &chunks),
                false,
            )
            .verdict
        };
        assert_eq!(
            verdict("Tokio spawns tasks on worker threads while Rayon splits loops [S1]."),
            Verdict::Supported
        );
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
            ev(&[s], &chunks),
            false,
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
    fn extractive_answer_quotes_a_sentence_found_in_two_sources_once() {
        let text = "Hotel stays are reimbursed up to 180 euros per night in Berlin.";
        let (a, _) = source("S1", "c1", text);
        let (b, _) = source("S2", "c2", &format!("{text} Meals are separate."));
        let answer = extractive_answer("What is the hotel limit in Berlin?", &[a, b]);
        assert_eq!(answer.matches("Hotel stays").count(), 1);
        assert!(answer.contains("[S1]"));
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

    #[test]
    fn extractive_answer_quotes_python_docstrings() {
        let (s, _) = source(
            "S1",
            "c1",
            "def boiler_pressure():\n    \"\"\"Return the boiler target pressure of 1.7 bar.\"\"\"\n    return 1.7\n",
        );
        let answer = extractive_answer("What is the boiler target pressure?", &[s]);
        assert!(
            answer.starts_with("Return the boiler target pressure of 1.7 bar. [S1]"),
            "{answer}"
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
            ev(&[s], &chunks),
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
            ev(&[s], &chunks),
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
        assess(&LexicalVerifier, 0, sentence, (0, 0), ev(&[s], &chunks))
    }

    #[test]
    fn locate_ends_on_a_word_boundary() {
        assert_eq!(
            locate("The timeout is 3", "Intro. The timeout is 30 seconds."),
            None
        );
        assert_eq!(
            locate("The timeout is 3", "Intro. The timeout is 3 seconds."),
            Some((7, 23))
        );
        assert_eq!(
            locate("The timeout is 3", "Intro. The timeout is 3.5 seconds."),
            None
        );
        assert_eq!(
            locate("The timeout is 3", "Intro. The timeout is 3. Next."),
            Some((7, 23))
        );
    }

    #[test]
    fn short_number_swaps_are_contradictions() {
        let claim = tokens("The cache keeps 3 entries per shard.");
        assert_eq!(
            swapped(&claim, &tokens("The cache keeps 5 entries per shard.")),
            Some("3".into())
        );
        assert_eq!(
            swapped(&claim, &tokens("The cache keeps 30 entries per shard.")),
            Some("3".into())
        );
        assert_eq!(
            swapped(&claim, &tokens("The cache keeps 3 entries per shard.")),
            None
        );
        let word = tokens("The service supports configuration reloads without restarts.");
        assert_eq!(
            swapped(
                &word,
                &tokens("The service supports config reloads without restarts.")
            ),
            None
        );
    }

    #[test]
    fn a_number_prefix_is_not_a_verbatim_quote() {
        let (s, c) = source("S1", "c1", "The default request timeout is 30 seconds.");
        let chunks = HashMap::from([(c.id.clone(), c)]);
        let check = guard(assess(
            &LexicalVerifier,
            0,
            "The default request timeout is 3 [S1]",
            (0, 0),
            ev(&[s], &chunks),
        ));
        assert_ne!(check.status, Some(ClaimStatus::Quoted));
        assert_ne!(check.verdict, Verdict::Supported);
        assert_eq!(check.contradictions, vec![Contradiction::Number]);
    }

    #[test]
    fn verbatim_sentence_is_supported_at_its_span_across_wrapped_comment_lines() {
        let check =
            exact("Lines longer than this are dropped and logged rather than buffered. [S1]");
        assert_eq!(check.verdict, Verdict::Supported);
        assert_eq!(check.status, Some(ClaimStatus::Quoted));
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
    fn uncited_supported_sentence_cites_its_evidence() {
        let check = exact("Lines longer than this are dropped and logged rather than buffered.");
        assert_eq!(check.verdict, Verdict::Supported);
        assert_eq!(check.cited, ["S1"]);
    }

    #[test]
    fn uncited_sentence_cites_only_the_source_that_supports_it() {
        let (s1, c1) = source("S1", "c1", "The pool keeps idle connections open.");
        let (s2, c2) = source("S2", "c2", "Each value in Rust has an owner.");
        let chunks = HashMap::from([(c1.id.clone(), c1), (c2.id.clone(), c2)]);
        let check = assess(
            &LexicalVerifier,
            0,
            "Each value in Rust has an owner.",
            (0, 0),
            ev(&[s1, s2], &chunks),
        );
        assert_eq!(check.verdict, Verdict::Supported);
        assert_eq!(check.cited, ["S2"]);
    }

    #[test]
    fn uncited_unsupported_sentence_stays_uncited() {
        let check = exact("The scheduler pins every task to one core.");
        assert_eq!(check.verdict, Verdict::Unsupported);
        assert!(check.cited.is_empty());
    }

    struct AllWords;

    impl Verifier for AllWords {
        fn id(&self) -> &str {
            "all-words"
        }

        fn entailment(&self, claim: &str, premises: &[String]) -> lumen_core::Result<Vec<f32>> {
            let words = |t: &str| -> HashSet<String> {
                t.to_lowercase()
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| !w.is_empty())
                    .map(str::to_string)
                    .collect()
            };
            let wanted = words(claim);
            Ok(premises
                .iter()
                .map(|p| f32::from(u8::from(wanted.is_subset(&words(p)))))
                .collect())
        }
    }

    fn asked(question: &str, sentence: &str, evidence: &str) -> ClaimCheck {
        let (s, c) = source("S1", "c1", evidence);
        let chunks = HashMap::from([(c.id.clone(), c)]);
        let context = Evidence {
            question,
            sources: &[s],
            chunks: &chunks,
        };
        check(&AllWords, 0, sentence, (0, 0), context, false)
    }

    #[test]
    fn context_taken_from_the_question_does_not_block_support() {
        let result = asked(
            "What are the two kinds of statements in Rust?",
            "The two kinds of statements in Rust are declaration statements and expression statements [S1].",
            "Declaration statements and expression statements are the kinds of statements.",
        );
        assert_eq!(result.verdict, Verdict::Supported);
        assert!(result.unmatched.is_empty());
    }

    #[test]
    fn a_question_restated_as_a_claim_is_not_support() {
        let result = asked(
            "Is the cache shared across threads?",
            "The cache is shared across threads [S1].",
            "The cache is local to each thread and never leaves it.",
        );
        assert_eq!(result.verdict, Verdict::Unsupported);
    }

    #[test]
    fn values_named_in_the_question_do_not_hide_a_swap() {
        let number = asked(
            "Does the pool keep 8 idle connections per host?",
            "By default the pool keeps 8 idle connections open per host [S1].",
            "By default the pool keeps 16 idle connections open per host.",
        );
        assert_eq!(number.unmatched, ["8"]);
        assert_ne!(number.verdict, Verdict::Supported);
        let name = asked(
            "How does Rayon run each spawned task?",
            "The scheduler in Rayon runs each spawned task on a worker thread pool [S1].",
            "The scheduler in Tokio runs each spawned task on a worker thread pool.",
        );
        assert_eq!(name.unmatched, ["Rayon"]);
        assert_ne!(name.verdict, Verdict::Supported);
    }

    #[test]
    fn paths_match_when_each_segment_is_in_the_evidence() {
        let scope = "the subscriptionsink type has a send method.";
        assert!(unmatched("Call SubscriptionSink::send to push.", "", scope, "").is_empty());
        assert_eq!(
            unmatched("Call SubscriptionSink::close to stop.", "", scope, ""),
            ["SubscriptionSink::close"]
        );
    }

    #[test]
    fn plural_ies_matches_singular_y() {
        assert_eq!(stem("libraries".into()), "library");
        assert_eq!(stem("entries".into()), "entry");
    }

    fn staged(sentence: &str, evidence: &str, staged: bool) -> ClaimCheck {
        let (s, c) = source("S1", "c1", evidence);
        let chunks = HashMap::from([(c.id.clone(), c)]);
        check(
            &LexicalVerifier,
            0,
            sentence,
            (0, 0),
            ev(&[s], &chunks),
            staged,
        )
    }

    #[test]
    fn staged_check_marks_a_changed_value_as_contradicted() {
        let result = staged(
            "The idle timeout is 60 seconds [S1].",
            "The idle timeout is 30 seconds.",
            true,
        );
        assert_eq!(result.status, Some(ClaimStatus::Contradicted));
        assert_eq!(result.verdict, Verdict::Unsupported);
        assert_eq!(result.unmatched, ["60"]);
        let unstaged = staged(
            "The idle timeout is 60 seconds [S1].",
            "The idle timeout is 30 seconds.",
            false,
        );
        assert_eq!(unstaged.verdict, Verdict::Unsupported);
    }

    #[test]
    fn staged_check_marks_a_flipped_negation_as_contradicted() {
        let result = staged(
            "The runtime does not use worker threads [S1].",
            "The runtime does use worker threads.",
            true,
        );
        assert_eq!(result.status, Some(ClaimStatus::Contradicted));
    }

    #[test]
    fn staged_check_passes_agreeing_claims_to_the_verifier() {
        let result = staged(
            "The idle timeout is 30 seconds [S1].",
            "The idle timeout is 30 seconds.",
            true,
        );
        assert_eq!(result.verdict, Verdict::Supported);
        assert_eq!(result.status, Some(ClaimStatus::Quoted));
        let other = staged(
            "Retries wait 30 seconds and the pool holds 8 connections [S1].",
            "The idle timeout is 30 seconds.",
            true,
        );
        assert_ne!(other.status, Some(ClaimStatus::Contradicted));
    }

    #[test]
    fn guard_names_the_status_of_each_verdict() {
        let (s, c) = source("S1", "c1", "Each value in Rust has an owner.");
        let chunks = HashMap::from([(c.id.clone(), c)]);
        let result = check(
            &LexicalVerifier,
            0,
            "Each value in Rust has an owner [S1].",
            (0, 10),
            ev(&[s], &chunks),
            false,
        );
        assert!(matches!(
            result.status,
            Some(ClaimStatus::Quoted | ClaimStatus::Entailed)
        ));
    }

    struct ByClaim(Vec<(&'static [&'static str], &'static str, f32)>);

    impl Verifier for ByClaim {
        fn id(&self) -> &str {
            "by-claim"
        }

        fn entailment(&self, claim: &str, premises: &[String]) -> lumen_core::Result<Vec<f32>> {
            Ok(premises
                .iter()
                .map(|premise| {
                    self.0
                        .iter()
                        .find(|(words, inside, _)| {
                            words.iter().all(|w| claim.contains(w)) && premise.contains(inside)
                        })
                        .map_or(0.0, |(_, _, score)| *score)
                })
                .collect())
        }
    }

    fn clause_check(verifier: &ByClaim, sentence: &str, text: &str) -> ClaimCheck {
        let (src, chunk) = source("S1", "c1", text);
        let sources = vec![src];
        let chunks = HashMap::from([(chunk.id.clone(), chunk)]);
        assess(verifier, 0, sentence, (0, 0), ev(&sources, &chunks))
    }

    const CACHE_CLAIM: &str =
        "The cache stores every entry on disk, and the server reloads them at startup.";
    const CACHE_TEXT: &str =
        "The cache keeps each entry in a file. The server reads those files when it boots.";

    #[test]
    fn a_sentence_held_by_its_clauses_scores_its_weakest_clause() {
        let verifier = ByClaim(vec![
            (&["cache", "server"], "", 0.1),
            (&["cache"], "cache", 0.9),
            (&["server"], "server", 0.6),
        ]);
        let check = clause_check(&verifier, CACHE_CLAIM, CACHE_TEXT);
        assert_eq!(check.score, 0.6);
        assert!(!check.evidence.is_empty());
        assert!(check.clause_decided);
    }

    #[test]
    fn a_partly_held_sentence_scores_its_weakest_clause() {
        let verifier = ByClaim(vec![
            (&["cache", "server"], "", 0.3),
            (&["cache"], "cache", 0.9),
            (&["server"], "server", 0.1),
        ]);
        let check = clause_check(&verifier, CACHE_CLAIM, CACHE_TEXT);
        assert_eq!(check.verdict, Verdict::Partial);
        assert_eq!(check.score, 0.1);
    }

    #[test]
    fn clause_evidence_keeps_a_numbered_claim_supported() {
        let verifier = ByClaim(vec![
            (&["pool", "queue"], "", 0.1),
            (&["pool"], "pool", 0.9),
            (&["queue"], "queue", 0.9),
        ]);
        let check = guard(clause_check(
            &verifier,
            "The pool has 4 workers, and each worker owns a queue.",
            "The pool runs 4 workers in total. Every worker owns a queue of jobs.",
        ));
        assert_eq!(check.verdict, Verdict::Supported);
        assert!(check.unmatched.is_empty(), "{:?}", check.unmatched);
    }
}
