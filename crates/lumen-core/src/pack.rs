use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::config::{PackConfig, PackObjective};
use crate::text::content_words;

#[derive(Debug, Clone)]
pub struct PackItem {
    pub chunk_id: String,
    pub document_id: String,
    pub revision: u32,
    pub ordinal: i64,
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub tokens: usize,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Source {
    pub tag: String,
    pub document_id: String,
    #[serde(default = "crate::types::first_revision")]
    pub revision: u32,
    pub chunk_ids: Vec<String>,
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub tokens: usize,
    pub score: f32,
}

fn new_tokens(item: &PackItem, chosen: &[&PackItem]) -> usize {
    let span = item.end.saturating_sub(item.start).max(1);
    let shared: usize = chosen
        .iter()
        .filter(|o| o.document_id == item.document_id)
        .map(|o| item.end.min(o.end).saturating_sub(item.start.max(o.start)))
        .sum::<usize>()
        .min(span);
    item.tokens - item.tokens * shared / span
}

pub fn pack(ranked: &[PackItem], budget: usize) -> Vec<Source> {
    group(by_rank(ranked, budget))
}

pub fn pack_with(ranked: &[PackItem], config: &PackConfig, query: &str) -> Vec<Source> {
    let budget = config.budget_tokens;
    let picked = match config.objective {
        PackObjective::Rank => return pack(ranked, budget),
        PackObjective::Mmr => by_mmr(ranked, budget, config.lambda),
        PackObjective::Submodular => by_coverage(ranked, budget, config.lambda, config.cap, query),
    };
    group(picked.into_iter().map(|i| &ranked[i]).collect())
}

fn by_rank(ranked: &[PackItem], budget: usize) -> Vec<&PackItem> {
    let mut chosen: Vec<&PackItem> = Vec::new();
    let mut used = 0;
    for item in ranked {
        let cost = new_tokens(item, &chosen);
        if used + cost > budget {
            continue;
        }
        used += cost;
        chosen.push(item);
    }
    chosen
}

fn relevance(position: usize, n: usize) -> f32 {
    1.0 - position as f32 / n.max(1) as f32
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f32 {
    let union = a.union(b).count();
    if union == 0 {
        return 0.0;
    }
    a.intersection(b).count() as f32 / union as f32
}

fn affordable(
    ranked: &[PackItem],
    picked: &[usize],
    used: usize,
    budget: usize,
) -> Vec<(usize, usize)> {
    let chosen: Vec<&PackItem> = picked.iter().map(|&i| &ranked[i]).collect();
    (0..ranked.len())
        .filter(|i| !picked.contains(i))
        .map(|i| (i, new_tokens(&ranked[i], &chosen)))
        .filter(|&(_, cost)| used + cost <= budget)
        .collect()
}

fn first_best(
    candidates: impl Iterator<Item = (usize, usize, f32)>,
) -> Option<(usize, usize, f32)> {
    candidates.fold(None, |best, c| match best {
        Some(b) if b.2 >= c.2 => Some(b),
        _ => Some(c),
    })
}

fn by_mmr(ranked: &[PackItem], budget: usize, lambda: f32) -> Vec<usize> {
    let n = ranked.len();
    let words: Vec<HashSet<String>> = ranked
        .iter()
        .map(|item| content_words(&item.text).into_iter().collect())
        .collect();
    let mut picked: Vec<usize> = Vec::new();
    let mut used = 0;
    loop {
        let scored = affordable(ranked, &picked, used, budget)
            .into_iter()
            .map(|(i, cost)| {
                let redundancy = picked
                    .iter()
                    .map(|&j| jaccard(&words[i], &words[j]))
                    .fold(0.0, f32::max);
                (
                    i,
                    cost,
                    lambda * relevance(i, n) - (1.0 - lambda) * redundancy,
                )
            });
        let Some((i, cost, _)) = first_best(scored) else {
            break;
        };
        used += cost;
        picked.push(i);
    }
    picked.sort_unstable();
    picked
}

struct Coverage<'a> {
    ranked: &'a [PackItem],
    counts: Vec<Vec<usize>>,
    lambda: f32,
    cap: usize,
}

impl Coverage<'_> {
    fn value(&self, picked: &[usize]) -> f32 {
        let terms = self.counts.first().map_or(0, Vec::len);
        let covered: usize = (0..terms)
            .map(|t| {
                picked
                    .iter()
                    .map(|&i| self.counts[i][t])
                    .sum::<usize>()
                    .min(self.cap)
            })
            .sum();
        let mut mass: HashMap<&str, f32> = HashMap::new();
        for &i in picked {
            *mass.entry(self.ranked[i].document_id.as_str()).or_default() +=
                relevance(i, self.ranked.len());
        }
        covered as f32 + self.lambda * mass.values().map(|m| m.sqrt()).sum::<f32>()
    }
}

fn by_coverage(
    ranked: &[PackItem],
    budget: usize,
    lambda: f32,
    cap: usize,
    query: &str,
) -> Vec<usize> {
    let mut terms = content_words(query);
    let mut seen = HashSet::new();
    terms.retain(|t| seen.insert(t.clone()));
    let counts = ranked
        .iter()
        .map(|item| {
            let words = content_words(&item.text);
            terms
                .iter()
                .map(|t| words.iter().filter(|w| *w == t).count())
                .collect()
        })
        .collect();
    let f = Coverage {
        ranked,
        counts,
        lambda,
        cap,
    };
    let mut picked: Vec<usize> = Vec::new();
    let mut used = 0;
    let mut value = 0.0;
    loop {
        let gains = affordable(ranked, &picked, used, budget)
            .into_iter()
            .map(|(i, cost)| {
                let mut with = picked.clone();
                with.push(i);
                (i, cost, f.value(&with) - value)
            })
            .filter(|&(_, _, gain)| gain > 0.0)
            .map(|(i, cost, gain)| (i, cost, gain / cost.max(1) as f32));
        let Some((i, cost, _)) = first_best(gains) else {
            break;
        };
        used += cost;
        picked.push(i);
        value = f.value(&picked);
    }
    let single = first_best(
        (0..ranked.len())
            .filter(|&i| ranked[i].tokens <= budget)
            .map(|i| (i, 0, f.value(&[i]))),
    );
    if let Some((i, _, v)) = single
        && v > value
    {
        picked = vec![i];
    }
    picked.sort_unstable();
    picked
}

fn group(chosen: Vec<&PackItem>) -> Vec<Source> {
    let mut groups: Vec<Vec<&PackItem>> = Vec::new();
    for item in chosen {
        let neighbour = groups.iter_mut().find(|g| {
            g.iter()
                .any(|o| o.document_id == item.document_id && (o.ordinal - item.ordinal).abs() == 1)
        });
        match neighbour {
            Some(group) => group.push(item),
            None => groups.push(vec![item]),
        }
    }
    groups
        .into_iter()
        .enumerate()
        .map(|(i, mut group)| {
            let score = group.iter().map(|g| g.score).fold(f32::MIN, f32::max);
            group.sort_by_key(|g| g.start);
            merge(format!("S{}", i + 1), &group, score)
        })
        .collect()
}

fn merge(tag: String, group: &[&PackItem], score: f32) -> Source {
    let mut text = String::new();
    let mut end = group[0].start;
    for item in group {
        if item.end <= end {
            continue;
        }
        let skip = end.saturating_sub(item.start);
        if !text.is_empty() && skip == 0 {
            text.push('\n');
        }
        text.extend(item.text.chars().skip(skip));
        end = item.end;
    }
    Source {
        tag,
        document_id: group[0].document_id.clone(),
        revision: group[0].revision,
        chunk_ids: group.iter().map(|g| g.chunk_id.clone()).collect(),
        start: group[0].start,
        end,
        tokens: crate::text::token_count(&text),
        text,
        score,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, doc: &str, ordinal: i64, start: usize, text: &str, score: f32) -> PackItem {
        PackItem {
            chunk_id: id.into(),
            document_id: doc.into(),
            revision: 1,
            ordinal,
            start,
            end: start + text.chars().count(),
            text: text.into(),
            tokens: crate::text::token_count(text),
            score,
        }
    }

    #[test]
    fn respects_budget_and_skips_oversized() {
        let ranked = [
            item("a", "d1", 0, 0, "one two three four five six", 0.9),
            item("b", "d2", 0, 0, "seven eight", 0.8),
        ];
        let packed = pack(&ranked, 3);
        assert_eq!(packed.len(), 1);
        assert_eq!(packed[0].chunk_ids, ["b"]);
    }

    #[test]
    fn overlapping_neighbours_cost_only_their_new_tokens() {
        let ranked = [
            item("a", "d", 0, 0, "one two three four", 0.9),
            item("b", "d", 1, 8, "three four five six", 0.8),
        ];
        let packed = pack(&ranked, 6);
        assert_eq!(packed.len(), 1);
        assert_eq!(packed[0].chunk_ids, ["a", "b"]);
        assert_eq!(packed[0].text, "one two three four five six");
    }

    #[test]
    fn merges_overlapping_neighbours() {
        let ranked = [
            item("b", "d", 1, 6, "world again", 0.9),
            item("a", "d", 0, 0, "hello world", 0.5),
        ];
        let packed = pack(&ranked, 100);
        assert_eq!(packed.len(), 1);
        assert_eq!(packed[0].text, "hello world again");
        assert_eq!((packed[0].start, packed[0].end), (0, 17));
        assert_eq!(packed[0].tag, "S1");
    }

    fn config(objective: PackObjective, budget: usize, lambda: f32, cap: usize) -> PackConfig {
        PackConfig {
            budget_tokens: budget,
            objective,
            lambda,
            cap,
        }
    }

    fn ids(sources: &[Source]) -> Vec<&str> {
        sources
            .iter()
            .flat_map(|s| s.chunk_ids.iter().map(String::as_str))
            .collect()
    }

    #[test]
    fn rank_objective_matches_the_plain_packer() {
        let ranked = [
            item("a", "d1", 0, 0, "one two three", 0.9),
            item("b", "d2", 0, 0, "four five six", 0.8),
        ];
        let c = config(PackObjective::Rank, 3, 0.7, 2);
        assert_eq!(ids(&pack_with(&ranked, &c, "one")), ids(&pack(&ranked, 3)));
    }

    #[test]
    fn mmr_skips_a_near_duplicate() {
        let ranked = [
            item("a", "d1", 0, 0, "lifetime borrow checker", 0.9),
            item("b", "d1", 5, 100, "lifetime borrow checker", 0.8),
            item("c", "d2", 0, 0, "drop trait impl", 0.7),
        ];
        let c = config(PackObjective::Mmr, 6, 0.5, 2);
        assert_eq!(ids(&pack_with(&ranked, &c, "lifetime")), ["a", "c"]);
        assert_eq!(ids(&pack(&ranked, 6)), ["a", "b"]);
    }

    #[test]
    fn coverage_prefers_a_missing_question_term() {
        let ranked = [
            item("a", "d1", 0, 0, "lifetime borrow lifetime", 0.9),
            item("b", "d1", 5, 100, "lifetime borrow lifetime", 0.8),
            item("c", "d2", 0, 0, "drop trait impl", 0.7),
        ];
        let c = config(PackObjective::Submodular, 6, 0.5, 2);
        let packed = pack_with(&ranked, &c, "how do lifetime borrow and drop interact");
        assert_eq!(ids(&packed), ["a", "c"]);
    }

    #[test]
    fn coverage_falls_back_to_the_best_single_item() {
        let ranked = [
            item(
                "big",
                "d1",
                0,
                0,
                "alpha beta gamma delta one two three four five six",
                0.9,
            ),
            item("small", "d2", 0, 0, "alpha zzz", 0.8),
        ];
        let c = config(PackObjective::Submodular, 10, 0.5, 1);
        let packed = pack_with(&ranked, &c, "alpha beta gamma delta");
        assert_eq!(ids(&packed), ["big"]);
    }
}
