use std::collections::HashMap;

pub fn reciprocal_rank_fusion(lists: &[Vec<String>], k: f32) -> Vec<(String, f32)> {
    let mut scores: HashMap<&str, f32> = HashMap::new();
    let mut first_seen: HashMap<&str, (usize, usize)> = HashMap::new();
    for (li, list) in lists.iter().enumerate() {
        for (rank, id) in list.iter().enumerate() {
            *scores.entry(id).or_default() += 1.0 / (k + rank as f32 + 1.0);
            first_seen.entry(id).or_insert((rank, li));
        }
    }
    let mut out: Vec<(String, f32)> = scores
        .into_iter()
        .map(|(id, s)| (id.to_string(), s))
        .collect();
    out.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| first_seen[a.0.as_str()].cmp(&first_seen[b.0.as_str()]))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn items_in_both_lists_rise() {
        let fused = reciprocal_rank_fusion(&[ids(&["a", "b", "c"]), ids(&["c", "d", "b"])], 60.0);
        let order: Vec<&str> = fused.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(order[0], "c");
        assert_eq!(order[1], "b");
        assert_eq!(fused.len(), 4);
    }

    #[test]
    fn ties_keep_first_seen_order() {
        let fused = reciprocal_rank_fusion(&[ids(&["a"]), ids(&["b"])], 60.0);
        assert_eq!(fused[0].0, "a");
    }
}
