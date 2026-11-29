use lumen_certify::{CertifiedVerdict, Preset, Trial, run_trial};
use lumen_stats::cp_upper;

const TRIALS: u64 = 200;
const ANSWERS: usize = 600;
const NULL_UNSUPPORTED: f64 = 0.10;
const MISS_SETTINGS: [[f64; 2]; 3] = [[0.0, 0.0], [0.1, 0.1], [0.3, 0.2]];

fn wrong_certificates(misses: [f64; 2]) -> u64 {
    let preset = Preset::named("certified").expect("preset");
    (0..TRIALS)
        .filter(|&seed| {
            let root = tempfile::tempdir().expect("tempdir");
            let trial = Trial {
                preset: preset.clone(),
                answers: ANSWERS,
                unsupported: NULL_UNSUPPORTED,
                misses,
                seed: 0x5eed_0000 + seed,
            };
            let verdict = run_trial(root.path(), &trial).expect("trial");
            matches!(verdict, CertifiedVerdict::Certified { .. })
        })
        .count() as u64
}

#[test]
fn null_population_is_rarely_certified_whatever_the_reviewers_miss() {
    let delta = Preset::named("certified").expect("preset").delta;
    for misses in MISS_SETTINGS {
        let wrong = wrong_certificates(misses);
        let upper = cp_upper(wrong, TRIALS, 0.001).expect("bound");
        assert!(
            upper <= delta,
            "misses {misses:?}: {wrong} wrong certificates in {TRIALS}, upper {upper}"
        );
    }
}
