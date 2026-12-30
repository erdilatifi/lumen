use lumen_stats::recipe::{Champion, Data, Example, Outcome, Settings, run};

const CLAIMS: usize = 400;
const SWITCH: usize = 200;
const TARGET: f64 = 0.05;

fn claims(rng: &mut fastrand::Rng, error_rate: impl Fn(usize) -> f64) -> Vec<Example> {
    (0..CLAIMS)
        .map(|i| Example {
            score: 0.6 + 0.4 * rng.f64(),
            shipped: true,
            label: rng.f64() >= error_rate(i),
        })
        .collect()
}

fn learned(stream: &[Example]) -> Outcome {
    let settings = Settings::new(0.5);
    let data = Data {
        train: &[],
        holdout: &[],
        stream,
        global: &[],
        unlabelled: &[],
        queries_used: 0,
        start: 0.5,
    };
    run(&data, Champion::shipped(0.5), &settings).unwrap()
}

#[test]
fn a_drop_in_quality_is_found_within_a_hundred_claims_and_the_cut_goes_back() {
    let mut rng = fastrand::Rng::with_seed(105);
    for _ in 0..50 {
        let stream = claims(&mut rng, |i| if i < SWITCH { 0.02 } else { 0.4 });
        let out = learned(&stream);
        let found = out.drift.alarm.expect("the drop is found");
        assert!(found < SWITCH + 100, "found at claim {found}");
        assert!(out.rolled_back);
        assert_eq!(out.champion.cut, 0.5);
    }
}

#[test]
fn steady_quality_at_the_limit_alarms_in_at_most_one_stream_of_twenty() {
    let (streams, limit) = (1_000, 0.05);
    let mut rng = fastrand::Rng::with_seed(106);
    let alarms = (0..streams)
        .filter(|_| learned(&claims(&mut rng, |_| TARGET)).drift.alarm.is_some())
        .count();
    assert!(
        alarms as f64 <= limit * streams as f64,
        "{alarms} alarms in {streams} streams"
    );
}
