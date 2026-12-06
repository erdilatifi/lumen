use lumen_stats::{
    Answer, ConfidenceSequence, ControlBatch, ControlTier, EProcess, Plan, Sentence, Stratum,
    ThresholdGrid, Verdict, beta_inc, binomial_cdf, certify, certify_strata, cp_interval, cp_lower,
    cp_upper, fixed_sequence, ppi_mean, required_n,
};
use proptest::prelude::*;

fn grid() -> ThresholdGrid {
    ThresholdGrid::new((0..10).map(|i| 0.95 - 0.05 * i as f64).collect()).unwrap()
}

fn answer() -> impl Strategy<Value = Answer> {
    prop::collection::vec((0.0..=1.0f64, any::<bool>()), 1..4).prop_map(|parts| Answer {
        sentences: parts
            .into_iter()
            .map(|(support, flagged)| Sentence { support, flagged })
            .collect(),
    })
}

fn tiers(missed: u64) -> [ControlTier; 2] {
    [("synthetic", missed), ("natural", 0)].map(|(name, missed)| ControlTier {
        name: name.into(),
        batches: vec![ControlBatch {
            controls: 100,
            missed,
            sentences: 600,
        }],
    })
}

fn chosen_threshold(verdict: &Verdict) -> Option<f64> {
    match verdict {
        Verdict::Certified { step, .. } => Some(step.threshold),
        Verdict::NotCertifiable { .. } => None,
    }
}

fn released(threshold: f64, answers: &[Answer]) -> u64 {
    answers
        .iter()
        .filter(|a| a.sentences.iter().any(|s| s.support >= threshold))
        .count() as u64
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn clopper_pearson_brackets_the_rate(n in 1u64..2000, share in 0.0..=1.0f64, delta in 0.001..0.2f64) {
        let k = (share * n as f64).floor() as u64;
        let rate = k as f64 / n as f64;
        let lower = cp_lower(k, n, delta).unwrap();
        let upper = cp_upper(k, n, delta).unwrap();
        prop_assert!(lower <= rate + 1e-12);
        prop_assert!(rate <= upper + 1e-12);
        prop_assert!((0.0..=1.0).contains(&lower) && (0.0..=1.0).contains(&upper));
    }

    #[test]
    fn upper_bound_widens_as_delta_shrinks(n in 1u64..2000, k_share in 0.0..1.0f64, delta in 0.002..0.2f64) {
        let k = (k_share * n as f64).floor() as u64;
        prop_assert!(cp_upper(k, n, delta / 2.0).unwrap() >= cp_upper(k, n, delta).unwrap() - 1e-12);
    }

    #[test]
    fn binomial_cdf_falls_as_rate_rises(n in 1u64..3000, k_share in 0.0..=1.0f64, p in 0.001..0.99f64) {
        let k = (k_share * n as f64).floor() as u64;
        let low = binomial_cdf(k, n, p).unwrap();
        let high = binomial_cdf(k, n, (p + 0.01).min(1.0)).unwrap();
        prop_assert!(high <= low + 1e-12);
        prop_assert!((0.0..=1.0).contains(&low));
    }

    #[test]
    fn required_n_is_the_smallest_passing_size(errors in 0u64..6, alpha in 0.005..0.2f64, delta in 0.001..0.1f64) {
        let n = required_n(errors, alpha, delta).unwrap();
        prop_assert!(binomial_cdf(errors, n, alpha).unwrap() <= delta);
        if n > errors + 1 {
            prop_assert!(binomial_cdf(errors, n - 1, alpha).unwrap() > delta);
        }
    }

    #[test]
    fn fixed_sequence_stops_at_the_first_failure(answers in prop::collection::vec(answer(), 1..300), target in 0.01..0.5f64) {
        let grid = grid();
        let sequence = fixed_sequence(&grid, &answers, target, 0.025).unwrap();
        let steps = &sequence.steps;
        let releasing: Vec<f64> = grid.points().iter().copied().filter(|&t| released(t, &answers) > 0).collect();
        prop_assert_eq!(steps.is_empty(), releasing.is_empty());
        prop_assert!(steps.iter().rev().skip(1).all(|s| s.passed));
        for (step, &threshold) in steps.iter().zip(&releasing) {
            prop_assert!(step.released > 0);
            prop_assert_eq!(step.threshold, threshold);
            prop_assert_eq!(step.released, released(threshold, &answers));
            prop_assert!(step.errors <= step.released);
        }
        for pair in steps.windows(2) {
            prop_assert!(pair[1].released >= pair[0].released);
        }
        match sequence.chosen() {
            Some(chosen) => prop_assert!(chosen.passed),
            None => prop_assert!(steps.first().is_none_or(|s| !s.passed)),
        }
    }

    #[test]
    fn confidence_sequence_only_narrows(xs in prop::collection::vec(prop::bool::weighted(0.1), 1..400)) {
        let mut sequence = ConfidenceSequence::new(0.05, 40).unwrap();
        let mut previous = sequence.interval();
        prop_assert_eq!(previous, (0.0, 1.0));
        for x in xs {
            sequence.observe(f64::from(u8::from(x))).unwrap();
            let current = sequence.interval();
            prop_assert!(current.0 >= previous.0 && current.1 <= previous.1);
            prop_assert!(current.0 <= current.1);
            prop_assert!(current.0 >= 0.0 && current.1 <= 1.0);
            previous = current;
        }
    }

    #[test]
    fn e_process_alarm_is_sticky(xs in prop::collection::vec(prop::bool::weighted(0.4), 1..400)) {
        let mut process = EProcess::new(0.05, 0.05).unwrap();
        prop_assert_eq!(process.wealth(), 1.0);
        let mut seen = false;
        for x in xs {
            process.observe(f64::from(u8::from(x))).unwrap();
            prop_assert!(process.wealth() > 0.0);
            prop_assert!(!seen || process.alarm());
            seen |= process.alarm();
        }
    }

    #[test]
    fn ppi_interval_is_ordered(
        labelled in prop::collection::vec((prop::bool::ANY, 0.0..=1.0f64), 2..80),
        unlabelled in prop::collection::vec(0.0..=1.0f64, 1..200),
    ) {
        let (y, f): (Vec<f64>, Vec<f64>) = labelled
            .into_iter()
            .map(|(label, score)| (f64::from(u8::from(label)), score))
            .unzip();
        let estimate = ppi_mean(&y, &f, &unlabelled, 0.95).unwrap();
        prop_assert!((0.0..=1.0).contains(&estimate.lambda));
        prop_assert!(estimate.std_error >= 0.0);
        prop_assert!(estimate.lower <= estimate.estimate && estimate.estimate <= estimate.upper);
    }

    #[test]
    fn beta_inc_is_a_monotone_probability(a in 0.1..1e4f64, b in 0.1..1e4f64, x in 0.0..=1.0f64, dx in 0.0..0.1f64) {
        let low = beta_inc(a, b, x).unwrap();
        let high = beta_inc(a, b, (x + dx).min(1.0)).unwrap();
        prop_assert!((0.0..=1.0).contains(&low));
        prop_assert!(high >= low - 1e-12);
    }

    #[test]
    fn binomial_identity_holds_to_a_million(n in 1u64..=1_000_000, k_share in 0.0..1.0f64, p in 0.0001..0.9999f64) {
        let k = ((k_share * n as f64).floor() as u64).min(n - 1);
        let cdf = binomial_cdf(k, n, p).unwrap();
        let tail = beta_inc((k + 1) as f64, (n - k) as f64, p).unwrap();
        prop_assert!((cdf - (1.0 - tail)).abs() <= 1e-9, "n={} k={} p={}: {} vs {}", n, k, p, cdf, 1.0 - tail);
    }

    #[test]
    fn clopper_pearson_upper_is_monotone_and_exact(n in 2u64..2000, k_share in 0.0..1.0f64, delta in 0.001..0.2f64) {
        let k = ((k_share * n as f64).floor() as u64).min(n - 2);
        let upper = cp_upper(k, n, delta).unwrap();
        prop_assert!(cp_upper(k + 1, n, delta).unwrap() >= upper - 1e-12);
        prop_assert!(cp_upper(k, n + 1, delta).unwrap() <= upper + 1e-12);
        prop_assert!((binomial_cdf(k, n, upper).unwrap() - delta).abs() <= 1e-10);
    }

    #[test]
    fn clopper_pearson_interval_covers(n in 1u64..=50, p in 0.0..=1.0f64, level in 0.5..0.999f64) {
        let mut coverage = 0.0;
        let mut below = 0.0;
        for k in 0..=n {
            let cdf = binomial_cdf(k, n, p).unwrap();
            let (lower, upper) = cp_interval(k, n, level).unwrap();
            if lower <= p && p <= upper {
                coverage += cdf - below;
            }
            below = cdf;
        }
        prop_assert!(coverage >= level - 1e-9, "coverage {} below {}", coverage, level);
    }

    #[test]
    fn required_n_is_monotone(errors in 0u64..6, alpha in 0.005..0.2f64, delta in 0.001..0.1f64) {
        let n = required_n(errors, alpha, delta).unwrap();
        prop_assert!(required_n(errors, alpha * 1.1, delta).unwrap() <= n);
        prop_assert!(required_n(errors + 1, alpha, delta).unwrap() >= n);
    }

    #[test]
    fn fixed_sequence_ignores_data_past_the_first_failure(answers in prop::collection::vec(answer(), 1..300), target in 0.01..0.5f64) {
        let grid = grid();
        let sequence = fixed_sequence(&grid, &answers, target, 0.025).unwrap();
        let Some(&last) = sequence.steps.last() else {
            prop_assert!(sequence.chosen().is_none());
            prop_assert!(grid.points().iter().all(|&t| answers.iter().all(|a| a.outcome(t).is_none())));
            return Ok(());
        };
        if let Some(chosen) = sequence.chosen() {
            let last_pass = sequence.steps.iter().rev().find(|s| s.passed).unwrap();
            prop_assert_eq!(chosen, last_pass);
        }
        if !last.passed {
            let changed: Vec<Answer> = answers
                .iter()
                .map(|a| Answer {
                    sentences: a
                        .sentences
                        .iter()
                        .map(|s| Sentence {
                            support: s.support,
                            flagged: s.flagged != (s.support < last.threshold),
                        })
                        .collect(),
                })
                .collect();
            prop_assert_eq!(fixed_sequence(&grid, &changed, target, 0.025).unwrap(), sequence);
        }
    }

    #[test]
    fn finer_delta_never_certifies_more(answers in prop::collection::vec(answer(), 1..300), target in 0.01..0.5f64) {
        let grid = grid();
        let passes = |delta: f64| {
            fixed_sequence(&grid, &answers, target, delta)
                .unwrap()
                .steps
                .iter()
                .filter(|s| s.passed)
                .count()
        };
        prop_assert!(passes(0.0125) <= passes(0.05));
    }

    #[test]
    fn certify_ignores_order_and_never_gains_from_misses(
        answers in prop::collection::vec(answer(), 1..300),
        missed in 0u64..10,
    ) {
        let grid = grid();
        let certificate = certify(Plan::certified(), &grid, &answers, &tiers(missed)).unwrap();
        let reversed: Vec<Answer> = answers.iter().rev().cloned().collect();
        prop_assert_eq!(&certify(Plan::certified(), &grid, &reversed, &tiers(missed)).unwrap(), &certificate);
        let worse = certify(Plan::certified(), &grid, &answers, &tiers(missed + 5)).unwrap();
        let strictest = |c: Option<f64>| c.unwrap_or(f64::INFINITY);
        prop_assert!(strictest(chosen_threshold(&worse.verdict)) >= strictest(chosen_threshold(&certificate.verdict)));
    }

    #[test]
    fn simultaneous_strata_equal_certify_at_split_delta(
        groups in prop::collection::vec(prop::collection::vec(answer(), 1..120), 1..4),
    ) {
        let grid = grid();
        let plan = Plan::new(0.05, 0.05 / groups.len() as f64).unwrap();
        let strata: Vec<Stratum> = groups
            .into_iter()
            .enumerate()
            .map(|(i, answers)| Stratum { name: i.to_string(), answers, tiers: tiers(0) })
            .collect();
        let joint = certify_strata(Plan::certified(), &grid, &strata, true).unwrap();
        for (stratum, (name, certificate)) in strata.iter().zip(&joint) {
            prop_assert_eq!(name, &stratum.name);
            prop_assert_eq!(certificate, &certify(plan, &grid, &stratum.answers, &stratum.tiers).unwrap());
        }
    }

    #[test]
    fn ppi_with_constant_predictions_is_the_labelled_mean(
        y in prop::collection::vec(0.0..=1.0f64, 2..80),
        unlabelled in 1usize..200,
        c in 0.0..=1.0f64,
    ) {
        let estimate = ppi_mean(&y, &vec![c; y.len()], &vec![c; unlabelled], 0.95).unwrap();
        let mean = y.iter().sum::<f64>() / y.len() as f64;
        prop_assert!((estimate.estimate - mean).abs() <= 1e-12);
    }
}

#[test]
fn e_process_rarely_alarms_under_the_null() {
    let (null_mean, delta, streams) = (0.05, 0.05, 2_000);
    let mut rng = fastrand::Rng::with_seed(6);
    let alarms = (0..streams)
        .filter(|_| {
            let mut process = EProcess::new(null_mean, delta).unwrap();
            for _ in 0..500 {
                process
                    .observe(f64::from(u8::from(rng.f64() < null_mean)))
                    .unwrap();
            }
            process.alarm()
        })
        .count();
    assert!(
        alarms as f64 <= 1.3 * delta * streams as f64,
        "{alarms} alarms in {streams} streams"
    );
}
