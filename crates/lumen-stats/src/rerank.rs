use serde::{Deserialize, Serialize};

use crate::StatsError;
use crate::gate::{DEFAULT_NOISE, DEFAULT_THRESHOLD, Thresholdout, mcnemar_one_sided, risk_upper};

pub const FEATURES: [&str; 7] = [
    "dense", "bm25", "rank", "cross", "support", "age", "affinity",
];
pub const DIM: usize = FEATURES.len();
pub const L2_PENALTY: f64 = 1.0;
pub const SWAP_P: f64 = 0.05;
pub const UNJUDGED_WEIGHT: f64 = 0.3;
pub const MIN_PROPENSITY: f64 = 0.05;
pub const MIN_PAIRS: usize = 20;
pub const DELTA: f64 = 0.05;
pub const TESTS: f64 = 2.0;
const NEWTON_STEPS: usize = 50;

pub type Weights = [f64; DIM];

pub const ZERO: Weights = [0.0; DIM];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub base: f64,
    pub x: Weights,
    #[serde(default)]
    pub position: Option<usize>,
    #[serde(default)]
    pub explored: bool,
    #[serde(default)]
    pub pair: Option<usize>,
    #[serde(default)]
    pub swapped: bool,
    #[serde(default)]
    pub tier: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Judged {
    pub candidate: usize,
    pub relevant: bool,
    pub weight: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Query {
    pub candidates: Vec<Candidate>,
    #[serde(default)]
    pub judged: Vec<Judged>,
    #[serde(default)]
    pub clicks: Vec<usize>,
    #[serde(default)]
    pub context: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
    pub base: f64,
    pub x: Weights,
    pub weight: f64,
}

pub fn is_zero(w: &Weights) -> bool {
    w.iter().all(|v| *v == 0.0)
}

pub fn delta(w: &Weights, x: &Weights) -> f64 {
    w.iter().zip(x).map(|(a, b)| a * b).sum()
}

pub fn order(candidates: &[Candidate], w: &Weights) -> Vec<usize> {
    let mut out: Vec<usize> = (0..candidates.len()).collect();
    if is_zero(w) {
        return out;
    }
    let score = |i: usize| candidates[i].base + delta(w, &candidates[i].x);
    out.sort_by(|&a, &b| {
        candidates[a]
            .tier
            .cmp(&candidates[b].tier)
            .then_with(|| score(b).total_cmp(&score(a)))
    });
    out
}

pub fn propensities(queries: &[Query]) -> Vec<Option<f64>> {
    let mut clicks: Vec<[f64; 2]> = Vec::new();
    for q in queries {
        let mut seen: Vec<usize> = Vec::new();
        for c in &q.candidates {
            let (true, Some(position), Some(top)) = (c.explored, c.position, c.pair) else {
                continue;
            };
            if position < top || position > top + 1 || seen.contains(&position) {
                continue;
            }
            seen.push(position);
            let clicked = q.clicks.iter().any(|&k| {
                q.candidates
                    .get(k)
                    .is_some_and(|o| o.position == Some(position))
            });
            if clicks.len() <= top {
                clicks.resize(top + 1, [0.0; 2]);
            }
            let assigned = if c.swapped { SWAP_P } else { 1.0 - SWAP_P };
            if clicked {
                clicks[top][position - top] += 1.0 / assigned;
            }
        }
    }
    let mut out = vec![Some(1.0)];
    for pair in clicks {
        let next = out.last().copied().flatten().and_then(|p| {
            (pair[0] > 0.0 && pair[1] > 0.0)
                .then(|| (p * pair[1] / pair[0]).clamp(MIN_PROPENSITY, 1.0))
        });
        out.push(next);
    }
    out
}

fn difference(a: &Candidate, b: &Candidate, weight: f64) -> Pair {
    let mut x = ZERO;
    for (i, v) in x.iter_mut().enumerate() {
        *v = a.x[i] - b.x[i];
    }
    Pair {
        base: a.base - b.base,
        x,
        weight,
    }
}

pub fn pairs(query: &Query, propensity: &[Option<f64>]) -> Vec<Pair> {
    let c = &query.candidates;
    let mut out = Vec::new();
    let judged = |i: usize| query.judged.iter().find(|j| j.candidate == i);
    for good in query.judged.iter().filter(|j| j.relevant) {
        let Some(positive) = c.get(good.candidate) else {
            continue;
        };
        for (i, negative) in c.iter().enumerate() {
            if negative.tier != positive.tier {
                continue;
            }
            let weight = match judged(i) {
                Some(j) if j.relevant => continue,
                Some(j) => j.weight,
                None if negative.position.is_some() => UNJUDGED_WEIGHT,
                None => continue,
            };
            out.push(difference(positive, negative, good.weight * weight));
        }
    }
    for &click in &query.clicks {
        let Some(positive) = c.get(click) else {
            continue;
        };
        let (true, Some(position)) = (positive.explored, positive.position) else {
            continue;
        };
        let Some(p) = propensity.get(position).copied().flatten() else {
            continue;
        };
        let mut seen: Vec<usize> = vec![position];
        for (i, negative) in c.iter().enumerate() {
            let Some(other) = negative.position else {
                continue;
            };
            if negative.tier != positive.tier || seen.contains(&other) || query.clicks.contains(&i)
            {
                continue;
            }
            if query
                .clicks
                .iter()
                .any(|&k| c.get(k).is_some_and(|o| o.position == Some(other)))
            {
                continue;
            }
            seen.push(other);
            out.push(difference(positive, negative, 1.0 / p));
        }
    }
    out
}

fn loss(pairs: &[Pair], w: &Weights, l2: f64) -> f64 {
    let penalty: f64 = w.iter().map(|v| v * v).sum::<f64>() * l2 / 2.0;
    pairs
        .iter()
        .map(|p| {
            let m = p.base + delta(w, &p.x);
            p.weight
                * if m > 0.0 {
                    (-m).exp().ln_1p()
                } else {
                    -m + m.exp().ln_1p()
                }
        })
        .sum::<f64>()
        + penalty
}

fn solve(mut a: [[f64; DIM]; DIM], mut b: Weights) -> Option<Weights> {
    for col in 0..DIM {
        let pivot = (col..DIM).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..DIM {
            let f = a[row][col] / a[col][col];
            let head = a[col];
            for (value, top) in a[row].iter_mut().zip(head).skip(col) {
                *value -= f * top;
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = ZERO;
    for row in (0..DIM).rev() {
        let tail: f64 = (row + 1..DIM).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - tail) / a[row][row];
    }
    Some(x)
}

pub fn train(pairs: &[Pair], l2: f64) -> Weights {
    let mut w = ZERO;
    if pairs.len() < MIN_PAIRS || l2.is_nan() || l2 <= 0.0 {
        return w;
    }
    for _ in 0..NEWTON_STEPS {
        let mut gradient = ZERO;
        let mut hessian = [[0.0; DIM]; DIM];
        for (i, row) in hessian.iter_mut().enumerate() {
            row[i] = l2;
            gradient[i] = l2 * w[i];
        }
        for p in pairs {
            let s = 1.0 / (1.0 + (p.base + delta(&w, &p.x)).exp());
            for i in 0..DIM {
                gradient[i] -= p.weight * s * p.x[i];
                for (h, x) in hessian[i].iter_mut().zip(&p.x) {
                    *h += p.weight * s * (1.0 - s) * p.x[i] * x;
                }
            }
        }
        let Some(step) = solve(hessian, gradient) else {
            break;
        };
        let now = loss(pairs, &w, l2);
        let mut size = 1.0;
        let mut next = w;
        for _ in 0..30 {
            for i in 0..DIM {
                next[i] = w[i] - size * step[i];
            }
            if loss(pairs, &next, l2) <= now {
                break;
            }
            size /= 2.0;
        }
        if loss(pairs, &next, l2) > now {
            break;
        }
        let moved: f64 = (0..DIM).map(|i| (next[i] - w[i]).abs()).sum();
        w = next;
        if moved < 1e-9 {
            break;
        }
    }
    w
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Replay {
    pub queries: u64,
    pub pairs: u64,
    pub relevant: u64,
    pub champion_found: u64,
    pub candidate_found: u64,
    pub wins: u64,
    pub losses: u64,
    pub train_gain: f64,
    pub holdout_gain: f64,
    pub gain: f64,
    pub p: f64,
    pub no_drop: bool,
    pub improved: bool,
    pub passed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Read {
    pub query: u32,
    pub seed: u64,
}

fn confirmed_over_shown(q: &Query) -> Vec<(usize, usize)> {
    let c = &q.candidates;
    let mut out = Vec::new();
    for good in q.judged.iter().filter(|j| j.relevant && j.weight >= 1.0) {
        let Some(positive) = c.get(good.candidate) else {
            continue;
        };
        for (i, negative) in c.iter().enumerate() {
            let judged = q.judged.iter().find(|j| j.candidate == i);
            let other = match judged {
                Some(j) if j.relevant => continue,
                Some(_) => true,
                None => negative.position.is_some(),
            };
            if other && negative.tier == positive.tier {
                out.push((good.candidate, i));
            }
        }
    }
    out
}

fn ordered_share(q: &Query, w: &Weights) -> Option<f64> {
    let pairs = confirmed_over_shown(q);
    if pairs.is_empty() {
        return None;
    }
    let mut rank = vec![0; q.candidates.len()];
    for (place, i) in order(&q.candidates, w).into_iter().enumerate() {
        rank[i] = place;
    }
    let right = pairs.iter().filter(|(g, o)| rank[*g] < rank[*o]).count();
    Some(right as f64 / pairs.len() as f64)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub champion: Weights,
    pub queries: Vec<Query>,
}

fn paired_change(groups: &[Group], candidate: &Weights) -> (f64, u64, u64, u64) {
    let (mut sum, mut n, mut wins, mut losses) = (0.0, 0_u64, 0_u64, 0_u64);
    for group in groups {
        for q in &group.queries {
            let (Some(before), Some(after)) = (
                ordered_share(q, &group.champion),
                ordered_share(q, candidate),
            ) else {
                continue;
            };
            n += 1;
            sum += after - before;
            wins += u64::from(after > before + 1e-12);
            losses += u64::from(before > after + 1e-12);
        }
    }
    (if n == 0 { 0.0 } else { sum / n as f64 }, n, wins, losses)
}

fn recall_in_context<'a>(queries: impl Iterator<Item = (&'a Query, &'a Weights)>) -> (u64, u64) {
    let (mut relevant, mut found) = (0, 0);
    for (q, w) in queries {
        let top: Vec<usize> = order(&q.candidates, w)
            .into_iter()
            .take(q.context)
            .collect();
        for j in q.judged.iter().filter(|j| j.relevant && j.weight >= 1.0) {
            relevant += 1;
            found += u64::from(top.contains(&j.candidate));
        }
    }
    (relevant, found)
}

pub fn mean_ordered_share(groups: &[Group], candidate: Option<&Weights>) -> f64 {
    let shares: Vec<f64> = groups
        .iter()
        .flat_map(|g| {
            g.queries
                .iter()
                .filter_map(|q| ordered_share(q, candidate.unwrap_or(&g.champion)))
        })
        .collect();
    if shares.is_empty() {
        0.0
    } else {
        shares.iter().sum::<f64>() / shares.len() as f64
    }
}

pub fn no_group_worse(groups: &[Group], candidate: &Weights) -> bool {
    groups.iter().all(|g| {
        let (gain, _, wins, losses) = paired_change(std::slice::from_ref(g), candidate);
        gain >= 0.0 && losses <= wins
    })
}

pub fn replay(
    train: &[Query],
    holdout: &[Query],
    champion: &Weights,
    candidate: &Weights,
    read: Read,
) -> Result<Replay, StatsError> {
    let group = |queries: &[Query]| Group {
        champion: *champion,
        queries: queries.to_vec(),
    };
    replay_groups(&[group(train)], &[group(holdout)], candidate, read)
}

pub fn replay_groups(
    train: &[Group],
    holdout: &[Group],
    candidate: &Weights,
    read: Read,
) -> Result<Replay, StatsError> {
    let (train_gain, _, _, _) = paired_change(train, candidate);
    let (holdout_gain, queries, wins, losses) = paired_change(holdout, candidate);
    let held = || {
        holdout
            .iter()
            .flat_map(|g| g.queries.iter().map(move |q| (q, &g.champion)))
    };
    let pairs = held()
        .map(|(q, _)| confirmed_over_shown(q).len() as u64)
        .sum();
    let (relevant, champion_found) = recall_in_context(held());
    let (_, candidate_found) = recall_in_context(held().map(|(q, _)| (q, candidate)));
    let thresholdout = Thresholdout {
        threshold: DEFAULT_THRESHOLD,
        noise: DEFAULT_NOISE,
        seed: read.seed,
    };
    let gain = thresholdout.answer(read.query, 4, train_gain, holdout_gain);
    let p = mcnemar_one_sided(wins, losses)?;
    let no_drop = gain >= 0.0;
    let improved = p < DELTA / TESTS && gain > 1e-9;
    Ok(Replay {
        queries,
        pairs,
        relevant,
        champion_found,
        candidate_found,
        wins,
        losses,
        train_gain,
        holdout_gain,
        gain,
        p,
        no_drop,
        improved,
        passed: no_drop && improved,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LocalRisk {
    pub errors: u64,
    pub released: u64,
    pub upper: f64,
    pub alpha: f64,
    pub passed: bool,
}

pub fn closed_by_noise(noise: f64, alpha: f64) -> bool {
    noise >= alpha
}

pub fn local_risk(
    errors: u64,
    released: u64,
    noise: f64,
    alpha: f64,
) -> Result<LocalRisk, StatsError> {
    let upper = risk_upper(errors, released, DELTA / TESTS)? + noise;
    Ok(LocalRisk {
        errors,
        released,
        upper,
        alpha,
        passed: upper <= alpha,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const READ: Read = Read { query: 0, seed: 0 };

    fn candidate(base: f64, support: f64, position: usize) -> Candidate {
        let mut x = ZERO;
        x[4] = support;
        Candidate {
            base,
            x,
            position: Some(position),
            explored: false,
            pair: None,
            swapped: false,
            tier: 0,
        }
    }

    fn query(clicks: Vec<usize>, judged: Vec<Judged>) -> Query {
        Query {
            candidates: vec![
                candidate(1.0, -0.4, 0),
                candidate(0.9, 0.4, 1),
                candidate(0.8, -0.4, 2),
            ],
            judged,
            clicks,
            context: 1,
        }
    }

    fn confirmed() -> Judged {
        Judged {
            candidate: 1,
            relevant: true,
            weight: 1.0,
        }
    }

    #[test]
    fn zero_weights_keep_the_order_even_against_the_base_score() {
        let mut q = query(vec![], vec![]);
        q.candidates[2].base = 9.0;
        assert_eq!(order(&q.candidates, &ZERO), vec![0, 1, 2]);
    }

    #[test]
    fn few_pairs_leave_the_weights_at_zero() {
        let one = pairs(&query(vec![], vec![confirmed()]), &[Some(1.0)]);
        assert!(one.len() < MIN_PAIRS);
        assert!(is_zero(&train(&one, L2_PENALTY)));
    }

    #[test]
    fn confirmed_evidence_moves_up_and_passes_replay() {
        let queries: Vec<Query> = (0..40).map(|_| query(vec![], vec![confirmed()])).collect();
        let all: Vec<Pair> = queries.iter().flat_map(|q| pairs(q, &[])).collect();
        let w = train(&all, L2_PENALTY);
        assert!(w[4] > 0.0);
        assert_eq!(order(&queries[0].candidates, &w)[0], 1);
        let r = replay(&queries, &queries, &ZERO, &w, READ).unwrap();
        assert!(r.passed && r.no_drop && r.candidate_found == 40);
        let back = replay(&queries, &queries, &w, &ZERO, READ).unwrap();
        assert!(!back.no_drop && !back.passed);
    }

    #[test]
    fn an_unchanged_ranking_does_not_pass_replay() {
        let queries = vec![query(vec![], vec![confirmed()])];
        let r = replay(&queries, &queries, &ZERO, &ZERO, READ).unwrap();
        assert!(r.no_drop && !r.improved && !r.passed);
    }

    #[test]
    fn clicks_without_exploration_make_no_pairs() {
        let clicked = query(vec![1], vec![]);
        assert!(pairs(&clicked, &[Some(1.0), Some(0.5), Some(0.3)]).is_empty());
        assert_eq!(propensities(&[clicked]), vec![Some(1.0)]);
    }

    fn explored(swapped: bool, clicked_position: usize) -> Query {
        let mut q = query(vec![], vec![]);
        for c in &mut q.candidates {
            c.explored = true;
        }
        for (i, c) in q.candidates.iter_mut().take(2).enumerate() {
            c.pair = Some(0);
            c.swapped = swapped;
            c.position = Some(if swapped { 1 - i } else { i });
        }
        let at = q
            .candidates
            .iter()
            .position(|c| c.position == Some(clicked_position))
            .unwrap();
        q.clicks = vec![at];
        q
    }

    #[test]
    fn swaps_recover_the_position_bias_and_weight_clicks_by_its_inverse() {
        let mut queries = Vec::new();
        for i in 0..100 {
            queries.push(explored(false, usize::from(i >= 67)));
        }
        let p = propensities(&queries);
        assert!((p[1].unwrap() - 33.0 / 67.0).abs() < 1e-9);
        let made = pairs(&explored(false, 1), &p);
        assert_eq!(made.len(), 2);
        assert!((made[0].weight - 67.0 / 33.0).abs() < 1e-9);
        assert_eq!(p.get(2).copied().flatten(), None);
    }

    #[test]
    fn a_swapped_click_counts_by_its_assignment_probability() {
        let p = propensities(&[explored(false, 0), explored(true, 1)]);
        assert!((p[1].unwrap() - 1.0).abs() < 1e-9);
        let p = propensities(&[explored(false, 0), explored(false, 0), explored(false, 1)]);
        assert!((p[1].unwrap() - 0.5).abs() < 1e-9);
    }

    #[test]
    fn the_noise_floor_keeps_local_risk_from_passing() {
        assert!(closed_by_noise(0.055, 0.05));
        assert!(!local_risk(0, 1_000_000, 0.055, 0.05).unwrap().passed);
        assert!(local_risk(0, 1000, 0.0, 0.05).unwrap().passed);
        assert!(!local_risk(100, 1000, 0.0, 0.05).unwrap().passed);
    }

    #[test]
    fn learned_weights_reorder_only_within_a_tier() {
        let mut q = query(vec![], vec![]);
        q.candidates[1].tier = 1;
        q.candidates[2].tier = 1;
        q.candidates[2].x[4] = 5.0;
        let mut w = ZERO;
        w[4] = 10.0;
        assert_eq!(order(&q.candidates, &w), vec![0, 2, 1]);
        q.candidates[0].x[4] = -5.0;
        assert_eq!(order(&q.candidates, &w)[0], 0);
    }

    #[test]
    fn no_pair_crosses_a_tier() {
        let mut q = query(vec![], vec![confirmed()]);
        q.candidates[0].tier = 1;
        let made = pairs(&q, &[]);
        assert_eq!(made.len(), 1);
        assert!((made[0].base - 0.1).abs() < 1e-9);
    }

    #[test]
    fn evidence_already_in_the_champion_context_passes_when_it_moves_above_the_rest() {
        let mut q = query(vec![], vec![confirmed()]);
        q.context = 2;
        let mut w = ZERO;
        w[4] = 10.0;
        let queries = vec![q; 50];
        let r = replay(&queries, &queries, &ZERO, &w, READ).unwrap();
        assert_eq!((r.champion_found, r.candidate_found), (50, 50));
        assert_eq!((r.wins, r.losses, r.pairs), (50, 0, 100));
        assert!(r.passed);
    }

    #[test]
    fn a_gain_on_the_training_queries_that_the_holdout_does_not_show_does_not_pass() {
        let mut w = ZERO;
        w[4] = 10.0;
        let trained = vec![query(vec![], vec![confirmed()]); 40];
        let mut against = query(
            vec![],
            vec![Judged {
                candidate: 0,
                relevant: true,
                weight: 1.0,
            }],
        );
        against.context = 1;
        let held = vec![against; 40];
        let r = replay(&trained, &held, &ZERO, &w, READ).unwrap();
        assert!(r.train_gain > 0.0 && r.holdout_gain < 0.0);
        assert!(!r.no_drop && !r.passed);
    }

    #[test]
    fn the_replay_test_gets_half_of_delta() {
        let mut w = ZERO;
        w[4] = 10.0;
        let win = query(vec![], vec![confirmed()]);
        let five = replay(&[], &vec![win.clone(); 5], &ZERO, &w, READ).unwrap();
        assert!(five.p < DELTA && five.p > DELTA / TESTS && !five.passed);
        let six = replay(&[], &vec![win; 6], &ZERO, &w, READ).unwrap();
        assert!(six.p < DELTA / TESTS && six.passed);
    }
}
