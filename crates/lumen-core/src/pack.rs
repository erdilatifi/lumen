use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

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
}
