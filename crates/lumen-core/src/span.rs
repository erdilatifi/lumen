use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::text::CharMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Span {
    pub document_id: String,
    pub start: usize,
    pub end: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<u32>,
}

impl Span {
    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn overlap(&self, other: &Span) -> usize {
        if self.document_id != other.document_id {
            return 0;
        }
        self.end
            .min(other.end)
            .saturating_sub(self.start.max(other.start))
    }
}

pub fn union(mut intervals: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    intervals.retain(|(s, e)| e > s);
    intervals.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(intervals.len());
    for (s, e) in intervals {
        match merged.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => merged.push((s, e)),
        }
    }
    merged
}

fn covered(gold: &Span, retrieved: &[Span]) -> usize {
    let clipped = retrieved
        .iter()
        .filter(|r| r.document_id == gold.document_id)
        .map(|r| (r.start.max(gold.start), r.end.min(gold.end)))
        .collect();
    union(clipped).iter().map(|(s, e)| e - s).sum()
}

pub fn gold_coverage(gold: &[Span], retrieved: &[Span]) -> f64 {
    let total: usize = gold.iter().map(Span::len).sum();
    if total == 0 {
        return 0.0;
    }
    let hit: usize = gold.iter().map(|g| covered(g, retrieved)).sum();
    hit as f64 / total as f64
}

pub fn context_precision(gold: &[Span], ranked: &[Span]) -> f64 {
    let mut hits = 0usize;
    let mut score = 0.0;
    for (rank, passage) in ranked.iter().enumerate() {
        if covered(passage, gold) > 0 {
            hits += 1;
            score += hits as f64 / (rank + 1) as f64;
        }
    }
    if hits == 0 { 0.0 } else { score / hits as f64 }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Anchor {
    pub text: String,
    pub prefix: String,
    pub suffix: String,
    pub content_hash: String,
}

pub const CONTEXT_CHARS: usize = 48;
pub const FUZZY_CONTEXT_CHARS: usize = 24;
const FUZZY_SLACK: usize = 64;

impl Anchor {
    pub fn capture(doc: &str, start: usize, end: usize) -> Self {
        Self::capture_at(doc, &CharMap::new(doc), start, end)
    }

    pub(crate) fn capture_at(doc: &str, map: &CharMap, start: usize, end: usize) -> Self {
        let end = end.min(map.char_len());
        let start = start.min(end);
        let slice = |s: usize, e: usize| doc[map.to_byte(s)..map.to_byte(e)].to_string();
        let text = slice(start, end);
        Self {
            content_hash: crate::content_hash(&text),
            prefix: slice(start.saturating_sub(CONTEXT_CHARS), start),
            suffix: slice(end, (end + CONTEXT_CHARS).min(map.char_len())),
            text,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Reanchor {
    Exact { start: usize, end: usize },
    Fuzzy { start: usize, end: usize },
    Stale,
}

pub fn reanchor(doc: &str, anchor: &Anchor) -> Reanchor {
    reanchor_at(doc, &CharMap::new(doc), anchor)
}

pub(crate) fn reanchor_at(doc: &str, map: &CharMap, anchor: &Anchor) -> Reanchor {
    let to_span =
        |byte_start: usize, byte_end: usize| (map.to_char(byte_start), map.to_char(byte_end));
    let exact: Vec<usize> = doc
        .match_indices(anchor.text.as_str())
        .map(|(i, _)| i)
        .collect();
    if !anchor.text.is_empty() && !exact.is_empty() {
        let best = exact
            .iter()
            .copied()
            .max_by_key(|&i| {
                (
                    context_score(doc, i, i + anchor.text.len(), anchor),
                    std::cmp::Reverse(i),
                )
            })
            .unwrap_or(exact[0]);
        let (start, end) = to_span(best, best + anchor.text.len());
        return Reanchor::Exact { start, end };
    }
    let prefix = tail(&anchor.prefix, FUZZY_CONTEXT_CHARS);
    let suffix = head(&anchor.suffix, FUZZY_CONTEXT_CHARS);
    if prefix.is_empty() || suffix.is_empty() {
        return Reanchor::Stale;
    }
    let max_len = anchor.text.chars().count() * 2 + FUZZY_SLACK;
    for (p, _) in doc.match_indices(prefix) {
        let body_start = p + prefix.len();
        if let Some(rel) = doc[body_start..].find(suffix)
            && map.to_char(body_start + rel) - map.to_char(body_start) <= max_len
        {
            let (start, end) = to_span(body_start, body_start + rel);
            return Reanchor::Fuzzy { start, end };
        }
    }
    Reanchor::Stale
}

fn context_score(doc: &str, start: usize, end: usize, anchor: &Anchor) -> usize {
    let before = &doc[..start];
    let after = &doc[end..];
    common_suffix(before, &anchor.prefix) + common_prefix(after, &anchor.suffix)
}

fn common_prefix(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

fn common_suffix(a: &str, b: &str) -> usize {
    a.chars()
        .rev()
        .zip(b.chars().rev())
        .take_while(|(x, y)| x == y)
        .count()
}

fn tail(s: &str, n: usize) -> &str {
    let count = s.chars().count();
    let skip = count.saturating_sub(n);
    s.char_indices().nth(skip).map_or("", |(i, _)| &s[i..])
}

fn head(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn span(start: usize, end: usize) -> Span {
        Span {
            document_id: "d".into(),
            start,
            end,
            revision: None,
        }
    }

    #[test]
    fn coverage_counts_each_gold_char_once() {
        let gold = [span(10, 20)];
        let retrieved = [span(0, 15), span(12, 18)];
        assert!((gold_coverage(&gold, &retrieved) - 0.8).abs() < 1e-9);
    }

    #[test]
    fn coverage_ignores_other_documents() {
        let gold = [span(0, 10)];
        let other = Span {
            document_id: "x".into(),
            start: 0,
            end: 10,
            revision: None,
        };
        assert_eq!(gold_coverage(&gold, &[other]), 0.0);
    }

    #[test]
    fn precision_rewards_evidence_ranked_above_noise() {
        let gold = [span(10, 20)];
        let noise = Span {
            document_id: "x".into(),
            start: 0,
            end: 100,
            revision: None,
        };
        let first = [span(0, 100), noise.clone()];
        let last = [noise.clone(), span(0, 100)];
        assert!((context_precision(&gold, &first) - 1.0).abs() < 1e-9);
        assert!((context_precision(&gold, &last) - 0.5).abs() < 1e-9);
        assert_eq!(context_precision(&gold, &[noise]), 0.0);
    }

    #[test]
    fn reanchor_exact_after_insertion() {
        let old = "alpha beta gamma delta epsilon";
        let anchor = Anchor::capture(old, 11, 16);
        let new = "zeta eta alpha beta gamma delta epsilon";
        assert_eq!(
            reanchor(new, &anchor),
            Reanchor::Exact { start: 20, end: 25 }
        );
    }

    #[test]
    fn reanchor_fuzzy_when_span_text_edited() {
        let old = "The quick brown fox jumps over the lazy dog near the river bank today";
        let anchor = Anchor::capture(old, 20, 30);
        let new = "The quick brown fox leaps over the lazy dog near the river bank today";
        match reanchor(new, &anchor) {
            Reanchor::Fuzzy { start, end } => assert_eq!(&new[start..end], "leaps over"),
            other => panic!("expected fuzzy, got {other:?}"),
        }
    }

    #[test]
    fn reanchor_stale_when_context_gone() {
        let anchor = Anchor::capture("one two three four five six seven", 8, 13);
        assert_eq!(
            reanchor("completely different text", &anchor),
            Reanchor::Stale
        );
    }

    proptest! {
        #[test]
        fn coverage_is_a_fraction(a in 0usize..500, l in 1usize..200, b in 0usize..500, m in 0usize..200) {
            let c = gold_coverage(&[span(a, a + l)], &[span(b, b + m)]);
            prop_assert!((0.0..=1.0).contains(&c));
        }

        #[test]
        fn union_is_disjoint_and_sorted(v in proptest::collection::vec((0usize..100, 0usize..100), 0..20)) {
            let u = union(v.into_iter().map(|(a, b)| (a.min(b), a.max(b))).collect());
            for w in u.windows(2) {
                prop_assert!(w[0].1 < w[1].0);
            }
        }
    }
}
