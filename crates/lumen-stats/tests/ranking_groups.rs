use lumen_stats::rerank::{Candidate, Group, Judged, Query, ZERO, no_group_worse};

fn query(good: usize) -> Query {
    let candidate = |base: f64, position: usize| {
        let mut x = [0.0; 7];
        x[0] = position as f64;
        Candidate {
            base,
            x,
            position: Some(position),
            explored: false,
            pair: None,
            swapped: false,
            tier: 0,
        }
    };
    Query {
        candidates: vec![candidate(1.0, 0), candidate(0.5, 1)],
        judged: vec![Judged {
            candidate: good,
            relevant: true,
            weight: 1.0,
        }],
        clicks: Vec::new(),
        context: 2,
    }
}

#[test]
fn one_group_made_worse_is_not_made_up_for_by_the_others() {
    let mut candidate = ZERO;
    candidate[0] = 10.0;
    let better = Group {
        champion: ZERO,
        queries: vec![query(1); 9],
    };
    let worse = Group {
        champion: ZERO,
        queries: vec![query(0)],
    };
    assert!(no_group_worse(std::slice::from_ref(&better), &candidate));
    assert!(!no_group_worse(&[better, worse], &candidate));
}
