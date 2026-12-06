use lumen_stats::{Design, FixedBet, cp_interval, first_passage};
use serde_json::{Value, json};

const RUNS: u64 = 10_000;
const LONG: u64 = 2_000;
const SEED: u64 = 2_026_112_901;

struct Stream {
    rng: fastrand::Rng,
    error: f64,
    miss: f64,
}

impl Stream {
    fn flagged(&mut self) -> bool {
        self.rng.f64() < self.error && self.rng.f64() >= self.miss
    }
}

fn design(alpha: f64, miss_upper: f64, delta: f64) -> Design {
    let null_mean = alpha * (1.0 - miss_upper);
    Design::new(null_mean, 3.0 * null_mean, delta).expect("design")
}

fn alarms(design: &Design, seed: u64, phases: &[(u64, f64, f64)]) -> Vec<Option<u64>> {
    (0..RUNS)
        .map(|run| {
            let mut bet = FixedBet::new(design);
            let mut stream = Stream {
                rng: fastrand::Rng::with_seed(seed.wrapping_add(run)),
                error: 0.0,
                miss: 0.0,
            };
            for &(labels, error, miss) in phases {
                stream.error = error;
                stream.miss = miss;
                for _ in 0..labels {
                    let flagged = stream.flagged();
                    if bet.observe(flagged) {
                        return bet.alarm();
                    }
                }
            }
            None
        })
        .collect()
}

fn rate(hits: u64) -> Value {
    let (low, high) = cp_interval(hits, RUNS, 0.95).expect("interval");
    json!({ "hits": hits, "runs": RUNS, "rate": hits as f64 / RUNS as f64, "cp95": [low, high] })
}

fn within(alarms: &[Option<u64>], from: u64, labels: u64) -> u64 {
    alarms
        .iter()
        .filter(|a| a.is_some_and(|n| n > from && n <= from + labels))
        .count() as u64
}

fn median_delay(alarms: &[Option<u64>], from: u64) -> Option<u64> {
    let mut delays: Vec<u64> = alarms
        .iter()
        .flatten()
        .filter(|n| **n > from)
        .map(|n| n - from)
        .collect();
    delays.sort_unstable();
    delays.get(delays.len() / 2).copied()
}

fn describe(design: &Design) -> Value {
    let exact = first_passage(
        design.null_mean,
        design.alternative,
        design.bet,
        design.log_threshold,
        100,
    )
    .expect("passage");
    json!({
        "null_mean": design.null_mean,
        "alternative": design.alternative,
        "delta": design.delta,
        "bet": design.bet,
        "log_threshold": design.log_threshold,
        "alarm_e_value": design.alarm_e_value(),
        "false_alarm_bound": design.false_alarm,
        "window": design.window,
        "power_at_window": design.power,
        "exact_power_within_100": exact.crossed[99],
    })
}

fn detection(design: &Design, seed: u64, error: f64, miss: f64, labels: u64) -> Value {
    let found = alarms(design, seed, &[(labels, error, miss)]);
    json!({
        "error": error,
        "miss": miss,
        "within": labels,
        "detected": rate(within(&found, 0, labels)),
        "median_delay": median_delay(&found, 0),
    })
}

fn false_alarm(design: &Design, seed: u64, error: f64, miss: f64) -> Value {
    let found = alarms(design, seed, &[(LONG, error, miss)]);
    json!({
        "error": error,
        "miss": miss,
        "labels": LONG,
        "alarmed": rate(within(&found, 0, LONG)),
    })
}

fn main() {
    let certified = design(0.05, 0.05, 0.05);
    let ideal = design(0.05, 0.0, 0.05);
    let loose = design(0.05, 0.10, 0.05);
    let high = design(0.01, 0.05, 0.01);

    let shifted = alarms(
        &certified,
        SEED + 70_000,
        &[(200, 0.05, 0.05), (100, 0.15, 0.05)],
    );
    let early = shifted
        .iter()
        .filter(|a| a.is_some_and(|n| n <= 200))
        .count() as u64;

    let report = json!({
        "label": "constructed",
        "seed": SEED,
        "runs": RUNS,
        "acceptance": {
            "design": describe(&certified),
            "detection": detection(&certified, SEED, 0.15, 0.05, 100),
            "false_alarm": false_alarm(&certified, SEED + 10_000, 0.05, 0.05),
        },
        "exploratory": {
            "ideal_reviewers": {
                "design": describe(&ideal),
                "detection": detection(&ideal, SEED + 20_000, 0.15, 0.0, 100),
            },
            "loose_miss_bound": {
                "design": describe(&loose),
                "detection": detection(&loose, SEED + 30_000, 0.15, 0.10, 100),
            },
            "healthy": false_alarm(&certified, SEED + 40_000, 0.04, 0.01),
            "conservative": false_alarm(&certified, SEED + 50_000, 0.05, 0.01),
            "late_shift": {
                "healthy_labels": 200,
                "alarmed_before_shift": rate(early),
                "detected_within_100_after": rate(within(&shifted, 200, 100)),
                "median_delay_after": median_delay(&shifted, 200),
            },
            "high": {
                "design": describe(&high),
                "detection": detection(&high, SEED + 60_000, 0.03, 0.05, high.window),
            },
        },
    });
    println!("{}", serde_json::to_string_pretty(&report).expect("json"));
}
