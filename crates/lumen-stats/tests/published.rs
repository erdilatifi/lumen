use lumen_stats::{cp_upper, required_n};

fn sizes(errors: &[u64], alpha: f64, delta: f64) -> Vec<u64> {
    errors
        .iter()
        .map(|&e| required_n(e, alpha, delta).unwrap())
        .collect()
}

#[test]
fn required_n_matches_roadmap_tables() {
    assert_eq!(sizes(&[0, 1, 2, 5], 0.05, 0.05), [59, 93, 124, 208]);
    assert_eq!(sizes(&[0, 1, 2, 5], 0.01, 0.01), [459, 662, 838, 1_307]);
    assert_eq!(sizes(&[0, 1, 2], 0.05, 0.025), [72, 110, 142]);
    assert_eq!(sizes(&[0, 1, 2], 0.05 * 0.95, 0.025), [76, 115, 150]);
    assert_eq!(sizes(&[0, 1, 2], 0.05 * 0.90, 0.025), [81, 122, 158]);
    assert_eq!(sizes(&[0, 1, 2], 0.01, 0.005), [528, 740, 924]);
    assert_eq!(sizes(&[0, 1, 2], 0.01 * 0.95, 0.005), [556, 779, 973]);
    assert_eq!(sizes(&[0, 1, 2], 0.01 * 0.90, 0.005), [587, 823, 1_027]);
}

#[test]
fn zero_miss_bounds_match_roadmap() {
    let pct = |n: u64, delta: f64| (cp_upper(0, n, delta).unwrap() * 1_000.0).round() / 10.0;
    assert_eq!(
        [pct(30, 0.0125), pct(60, 0.0125), pct(100, 0.0125)],
        [13.6, 7.0, 4.3]
    );
    assert_eq!(
        [pct(30, 0.0025), pct(60, 0.0025), pct(100, 0.0025)],
        [18.1, 9.5, 5.8]
    );
}
