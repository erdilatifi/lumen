use std::collections::HashMap;
use std::sync::LazyLock;

use lumen_core::events::{ClaimCheck, EvidenceSpan};
use lumen_core::pack::Source;
use lumen_core::text::{CharMap, lexical_overlap, prose_sentence_ranges, sentence_ranges};
use lumen_core::traits::Verifier;
use lumen_core::types::{Chunk, Verdict};
use regex::Regex;

static CITATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[(S\d+)\]").expect("citation regex"));
static LEADING_TAGS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*\[S\d+\])+").expect("leading tags regex"));

const PREMISES: usize = 6;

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
            for (s, e) in prose_sentence_ranges(&chunk.text) {
                let text = collapse(&chunk.text[s..e]);
                if text.chars().count() < 12 {
                    continue;
                }
                out.push(Premise {
                    tag: source.tag.clone(),
                    document_id: chunk.document_id.clone(),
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
    let cited = citations(sentence);
    let claim = strip_citations(sentence);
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
    }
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

pub fn extractive_answer(query: &str, sources: &[Source]) -> String {
    let mut scored: Vec<(f32, usize, usize, String)> = Vec::new();
    for (si, source) in sources.iter().enumerate() {
        for (order, (s, e)) in prose_sentence_ranges(&source.text).into_iter().enumerate() {
            let sentence = collapse(&source.text[s..e])
                .trim_start_matches(['-', '*', '+', '>', ' '])
                .to_string();
            let words = sentence.split_whitespace().count();
            if !(5..=60).contains(&words) || sentence.starts_with('#') || sentence.contains("```") {
                continue;
            }
            let score = lexical_overlap(query, &sentence) - si as f32 * 0.02;
            scored.push((
                score,
                si,
                order,
                format!("{} [{}]", sentence.trim_end(), source.tag),
            ));
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut chosen: Vec<(usize, usize, String)> = scored
        .into_iter()
        .filter(|s| s.0 >= 0.25)
        .take(3)
        .map(|(_, si, order, text)| (si, order, text))
        .collect();
    if chosen.is_empty() {
        return crate::answer::REFUSAL.to_string();
    }
    chosen.sort();
    chosen
        .into_iter()
        .map(|(_, _, t)| t)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
