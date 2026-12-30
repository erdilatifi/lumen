use lumen_stats::recipe::{Champion, Data, Example, Outcome, Settings, run};

const LABELS: usize = 600;
const SWITCH: usize = 200;
const RUNS: usize = 51;
const MOST_LABELS_TO_ALARM: usize = 300;
const TARGET: f64 = 0.05;

fn labelled(rng: &mut fastrand::Rng, error_rate: impl Fn(usize) -> f64) -> Vec<Example> {
    (0..LABELS)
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
fn a_sudden_drop_is_found_within_300_labels_when_every_claim_is_labelled_and_the_cut_goes_back() {
    let mut rng = fastrand::Rng::with_seed(105);
    let mut delays: Vec<usize> = (0..RUNS)
        .map(|_| {
            let stream = labelled(&mut rng, |i| if i < SWITCH { 0.02 } else { 0.4 });
            let out = learned(&stream);
            assert_eq!(out.rolled_back, out.drift.alarm.is_some());
            assert!(!out.rolled_back || out.champion.cut == 0.5);
            out.drift
                .alarm
                .and_then(|found| found.checked_sub(SWITCH))
                .unwrap_or(usize::MAX)
        })
        .collect();
    delays.sort_unstable();
    let median = delays[RUNS / 2];
    assert!(median <= MOST_LABELS_TO_ALARM, "delays {delays:?}");
}

#[test]
fn steady_quality_at_the_limit_alarms_in_at_most_one_stream_of_twenty() {
    let (streams, limit) = (1_000, 0.05);
    let mut rng = fastrand::Rng::with_seed(106);
    let alarms = (0..streams)
        .filter(|_| {
            learned(&labelled(&mut rng, |_| TARGET))
                .drift
                .alarm
                .is_some()
        })
        .count();
    assert!(
        alarms as f64 <= limit * streams as f64,
        "{alarms} alarms in {streams} streams"
    );
}
