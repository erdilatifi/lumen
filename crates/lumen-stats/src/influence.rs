use serde::{Deserialize, Serialize};

pub const MAX_LABELLER_SHARE: f64 = 0.25;

const TOLERANCE: f64 = 1e-12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Weighted {
    pub weight: f64,
    pub labellers: Vec<usize>,
    pub order: f64,
    #[serde(default)]
    pub fixed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Capped {
    pub keep: Vec<bool>,
    pub limit: f64,
    pub labellers: usize,
    pub dropped: usize,
    pub max_share: f64,
}

pub fn limit(labellers: usize) -> f64 {
    match labellers {
        0 => 1.0,
        k => MAX_LABELLER_SHARE.max(1.0 / k as f64),
    }
}

pub fn shares(items: &[Weighted], keep: &[bool]) -> Vec<(usize, f64)> {
    let mut totals: Vec<(usize, f64)> = Vec::new();
    let mut whole = 0.0;
    for (item, _) in items.iter().zip(keep).filter(|(_, k)| **k) {
        if item.labellers.is_empty() {
            continue;
        }
        let part = item.weight / item.labellers.len() as f64;
        whole += item.weight;
        for &l in &item.labellers {
            match totals.iter_mut().find(|(id, _)| *id == l) {
                Some((_, sum)) => *sum += part,
                None => totals.push((l, part)),
            }
        }
    }
    if whole <= 0.0 {
        return Vec::new();
    }
    totals.sort_by_key(|(l, _)| *l);
    totals.into_iter().map(|(l, s)| (l, s / whole)).collect()
}

pub fn max_share(items: &[Weighted], keep: &[bool]) -> f64 {
    shares(items, keep)
        .into_iter()
        .map(|(_, s)| s)
        .fold(0.0, f64::max)
}

pub fn cap(items: &[Weighted]) -> Capped {
    let mut present: Vec<usize> = items
        .iter()
        .flat_map(|i| i.labellers.iter().copied())
        .collect();
    present.sort_unstable();
    present.dedup();
    let limit = limit(present.len());
    let mut keep = vec![true; items.len()];
    loop {
        let over = shares(items, &keep)
            .into_iter()
            .filter(|(_, s)| *s > limit + TOLERANCE)
            .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
        let Some((labeller, _)) = over else { break };
        let victim = (0..items.len())
            .filter(|&i| keep[i] && !items[i].fixed && items[i].labellers.contains(&labeller))
            .max_by(|&a, &b| items[a].order.total_cmp(&items[b].order).then(b.cmp(&a)));
        match victim {
            Some(i) => keep[i] = false,
            None => break,
        }
    }
    Capped {
        dropped: keep.iter().filter(|k| !**k).count(),
        max_share: max_share(items, &keep),
        keep,
        limit,
        labellers: present.len(),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn item(labellers: &[usize], order: f64) -> Weighted {
        Weighted {
            weight: 1.0,
            labellers: labellers.to_vec(),
            order,
            fixed: false,
        }
    }

    #[test]
    fn four_even_labellers_are_untouched() {
        let items: Vec<Weighted> = (0..40).map(|i| item(&[i % 4], i as f64)).collect();
        let capped = cap(&items);
        assert_eq!(capped.dropped, 0);
        assert!((capped.max_share - 0.25).abs() < 1e-12);
    }

    #[test]
    fn a_dominant_labeller_is_cut_to_the_limit() {
        let mut items: Vec<Weighted> = (0..90).map(|i| item(&[0], i as f64)).collect();
        items.extend((0..30).map(|i| item(&[1 + i % 3], 100.0 + i as f64)));
        let capped = cap(&items);
        assert!(capped.max_share <= 0.25 + 1e-9);
        assert_eq!(capped.dropped, 90 - 10);
        assert_eq!(capped.keep.iter().filter(|k| **k).count(), 40);
    }

    #[test]
    fn the_highest_order_items_go_first() {
        let mut items: Vec<Weighted> = (0..8).map(|i| item(&[0], i as f64)).collect();
        items.extend((0..8).map(|i| item(&[1 + i % 4], 100.0 + i as f64)));
        let capped = cap(&items);
        assert!(capped.keep[0] && !capped.keep[7]);
    }

    #[test]
    fn fewer_than_four_labellers_share_equally() {
        let mut items: Vec<Weighted> = (0..30).map(|i| item(&[0], i as f64)).collect();
        items.extend((0..10).map(|i| item(&[1], i as f64)));
        let capped = cap(&items);
        assert!((capped.limit - 0.5).abs() < 1e-12);
        assert!(capped.max_share <= 0.5 + 1e-9);
        assert_eq!(capped.keep.iter().filter(|k| **k).count(), 20);
    }

    #[test]
    fn a_single_labeller_cannot_be_capped() {
        let items: Vec<Weighted> = (0..10).map(|i| item(&[7], i as f64)).collect();
        let capped = cap(&items);
        assert_eq!(capped.dropped, 0);
        assert_eq!(capped.labellers, 1);
        assert_eq!(capped.limit, 1.0);
    }

    #[test]
    fn shared_items_split_their_weight() {
        let items = vec![item(&[0, 1], 0.0), item(&[2], 1.0)];
        let s = shares(&items, &[true, true]);
        assert_eq!(s, vec![(0, 0.25), (1, 0.25), (2, 0.5)]);
    }

    #[test]
    fn fixed_items_are_never_dropped() {
        let mut items: Vec<Weighted> = (0..30).map(|i| item(&[0], i as f64)).collect();
        items.extend((0..30).map(|i| item(&[1 + i % 3], 100.0 + i as f64)));
        items[0].fixed = true;
        items[29].fixed = true;
        let capped = cap(&items);
        assert!(capped.keep[0] && capped.keep[29]);
    }

    #[test]
    fn weights_count_not_items() {
        let mut items = vec![item(&[0], 0.0), item(&[0], 1.0)];
        items[0].weight = 0.5;
        items[1].weight = 0.5;
        items.extend((1..4).map(|l| item(&[l], l as f64)));
        let capped = cap(&items);
        assert_eq!(capped.dropped, 0);
        assert!((capped.max_share - 0.25).abs() < 1e-12);
    }

    proptest! {
        #[test]
        fn no_labeller_exceeds_the_limit_when_items_are_unshared(
            owners in proptest::collection::vec(0usize..8, 8..200)
        ) {
            let items: Vec<Weighted> = owners
                .iter()
                .enumerate()
                .map(|(i, &o)| item(&[o], i as f64))
                .collect();
            let capped = cap(&items);
            let kept = capped.keep.iter().filter(|k| **k).count();
            if kept > 0 {
                prop_assert!(capped.max_share <= capped.limit + 1e-9);
            }
        }

        #[test]
        fn capping_is_deterministic_and_idempotent(
            owners in proptest::collection::vec(0usize..6, 8..120)
        ) {
            let items: Vec<Weighted> = owners
                .iter()
                .enumerate()
                .map(|(i, &o)| item(&[o], i as f64))
                .collect();
            let first = cap(&items);
            prop_assert_eq!(&first, &cap(&items));
            let kept: Vec<Weighted> = items
                .iter()
                .zip(&first.keep)
                .filter(|(_, k)| **k)
                .map(|(i, _)| i.clone())
                .collect();
            prop_assert_eq!(cap(&kept).dropped, 0);
        }
    }
}
