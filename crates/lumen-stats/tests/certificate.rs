use lumen_stats::{
    ASSUMED_MISS_RATES, Answer, ControlBatch, ControlTier, Plan, Sentence, StatsError, Stratum,
    ThresholdGrid, Verdict, certify, certify_strata, miss_bound,
};

fn grid() -> ThresholdGrid {
    ThresholdGrid::new((0..10).map(|i| 0.95 - 0.05 * i as f64).collect()).unwrap()
}

fn tier(name: &str, controls: u64, missed: u64) -> ControlTier {
    ControlTier {
        name: name.into(),
        batches: vec![ControlBatch {
            controls,
            missed,
            sentences: controls * 6,
        }],
    }
}

fn tiers(missed: u64) -> [ControlTier; 2] {
    [tier("synthetic", 100, missed), tier("natural", 100, 0)]
}

fn answers(count: usize, flagged_every: usize, support: f64) -> Vec<Answer> {
    (0..count)
        .map(|i| Answer {
            sentences: vec![Sentence {
                support,
                flagged: flagged_every > 0 && i % flagged_every == 0,
            }],
        })
        .collect()
}

#[test]
fn sample_size_table_matches_the_spec() {
    let rows = [
        (Plan::certified(), 0.05, [76, 115, 150]),
        (Plan::certified(), 0.10, [81, 122, 158]),
        (Plan::high(), 0.05, [556, 779, 973]),
        (Plan::high(), 0.10, [587, 823, 1027]),
    ];
    for (plan, miss, want) in rows {
        for (errors, n) in want.into_iter().enumerate() {
            assert_eq!(
                plan.sample_size(1.0, errors as u64, miss).unwrap(),
                n,
                "{plan:?} miss={miss} errors={errors}"
            );
        }
    }
}

#[test]
fn sample_size_scales_by_release_share() {
    let plan = Plan::certified();
    assert_eq!(plan.sample_size(0.5, 0, 0.05).unwrap(), 152);
    assert!(matches!(
        plan.sample_size(0.0, 0, 0.05),
        Err(StatsError::InvalidArgument {
            name: "release_share",
            ..
        })
    ));
    assert!(matches!(
        plan.sample_size(1.0, 0, 1.0),
        Err(StatsError::InvalidArgument {
            name: "assumed_miss",
            ..
        })
    ));
}

#[test]
fn clean_sample_is_certified_at_the_lowest_threshold() {
    let certificate = certify(
        Plan::certified(),
        &grid(),
        &answers(400, 0, 0.99),
        &tiers(0),
    )
    .unwrap();
    let Verdict::Certified {
        step,
        released_share,
    } = certificate.verdict
    else {
        panic!("expected a certificate, got {:?}", certificate.verdict);
    };
    assert_eq!(step.threshold, *grid().points().last().unwrap());
    assert_eq!(released_share, 1.0);
    assert_eq!(certificate.sampled, 400);
    assert!(certificate.miss.upper > 0.0 && certificate.miss.upper < 0.05);
    assert!((certificate.target - 0.05 * (1.0 - certificate.miss.upper)).abs() < 1e-15);
    let assumed: Vec<f64> = certificate
        .sensitivity
        .iter()
        .map(|s| s.assumed_miss)
        .collect();
    assert_eq!(assumed, ASSUMED_MISS_RATES);
}

#[test]
fn noisy_sample_reports_the_alpha_it_could_certify() {
    let certificate = certify(
        Plan::certified(),
        &grid(),
        &answers(400, 5, 0.99),
        &tiers(0),
    )
    .unwrap();
    let Verdict::NotCertifiable { certifiable_alpha } = certificate.verdict else {
        panic!("expected no certificate, got {:?}", certificate.verdict);
    };
    let alpha = certifiable_alpha.unwrap();
    assert!(alpha > 0.2 && alpha < 0.35, "certifiable alpha {alpha}");
}

#[test]
fn thresholds_that_release_nothing_are_skipped() {
    let top = ThresholdGrid::new(vec![1.0, 0.95, 0.9]).unwrap();
    let certificate = certify(Plan::certified(), &top, &answers(400, 0, 0.92), &tiers(0)).unwrap();
    let Verdict::Certified { step, .. } = certificate.verdict else {
        panic!("expected a certificate, got {:?}", certificate.verdict);
    };
    assert_eq!(step.threshold, 0.9);
    assert_eq!(certificate.sequence.steps.len(), 1);
}

#[test]
fn nothing_released_has_no_certifiable_alpha() {
    let certificate =
        certify(Plan::certified(), &grid(), &answers(200, 0, 0.1), &tiers(0)).unwrap();
    assert_eq!(
        certificate.verdict,
        Verdict::NotCertifiable {
            certifiable_alpha: None
        }
    );
}

#[test]
fn higher_assumed_miss_never_helps() {
    let certificate = certify(
        Plan::certified(),
        &grid(),
        &answers(150, 0, 0.99),
        &tiers(0),
    )
    .unwrap();
    let certified: Vec<bool> = certificate
        .sensitivity
        .iter()
        .map(|s| matches!(s.verdict, Verdict::Certified { .. }))
        .collect();
    assert!(certified.windows(2).all(|w| w[0] >= w[1]), "{certified:?}");
}

#[test]
fn certify_rejects_bad_inputs() {
    assert_eq!(
        certify(Plan::certified(), &grid(), &[], &tiers(0)),
        Err(StatsError::EmptySample)
    );
    let few = [tier("synthetic", 59, 0), tier("natural", 100, 0)];
    assert!(matches!(
        certify(Plan::certified(), &grid(), &answers(10, 0, 0.9), &few),
        Err(StatsError::TooFewControls {
            have: 59,
            need: 60,
            ..
        })
    ));
    let crowded = [
        ControlTier {
            name: "synthetic".into(),
            batches: vec![ControlBatch {
                controls: 100,
                missed: 0,
                sentences: 400,
            }],
        },
        tier("natural", 100, 0),
    ];
    assert!(matches!(
        certify(Plan::certified(), &grid(), &answers(10, 0, 0.9), &crowded),
        Err(StatsError::ControlsOverCap { .. })
    ));
    assert!(matches!(
        certify(
            Plan::certified(),
            &grid(),
            &answers(10, 0, 0.9),
            &tiers(101)
        ),
        Err(StatsError::MissedExceedsControls { .. })
    ));
    assert!(Plan::new(0.0, 0.05).is_err());
    assert_eq!(ThresholdGrid::new(vec![0.5]), Err(StatsError::InvalidGrid));
    assert_eq!(
        ThresholdGrid::new(vec![0.5, 0.6]),
        Err(StatsError::InvalidGrid)
    );
}

#[test]
fn miss_bound_picks_the_worse_tier() {
    let bound = miss_bound(
        &[tier("synthetic", 100, 2), tier("natural", 100, 10)],
        0.0125,
    )
    .unwrap();
    assert_eq!(bound.binding_tier, 1);
    assert_eq!(bound.upper, bound.per_tier[1]);
    assert!(bound.per_tier[1] > bound.per_tier[0]);
}

#[test]
fn simultaneous_strata_split_delta() {
    let strata: Vec<Stratum> = ["code", "prose", "tables"]
        .into_iter()
        .map(|name| Stratum {
            name: name.into(),
            answers: answers(300, 0, 0.99),
            tiers: tiers(0),
        })
        .collect();
    let joint = certify_strata(Plan::certified(), &grid(), &strata, true).unwrap();
    let separate = certify_strata(Plan::certified(), &grid(), &strata, false).unwrap();
    assert_eq!(joint.len(), 3);
    assert_eq!(joint[0].0, "code");
    assert!((joint[0].1.plan.delta - 0.05 / 3.0).abs() < 1e-15);
    assert_eq!(separate[0].1.plan.delta, 0.05);
    assert_eq!(
        certify_strata(Plan::certified(), &grid(), &[], true),
        Err(StatsError::EmptyStrata)
    );
}
