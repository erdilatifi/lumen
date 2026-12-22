use lumen_stats::corpus::{CorpusVerdict, Model, pilot_grid, standardize};
use lumen_stats::{
    Answer, ControlBatch, ControlTier, Plan, Sentence, ThresholdGrid, Verdict, certify,
};

const PASSAGES: usize = 300;
const BUDGET: usize = 10;
const WEAK: f64 = 3.5;
const STRONG: f64 = 4.5;
const PRIOR: f64 = 0.3;
const FALSE_FLAG: f64 = 0.005;
const POPULATION: usize = 20_000;
const PILOT: usize = 500;
const SAMPLED: usize = 800;
const TRIALS: usize = 1_000;

#[derive(Clone, Copy)]
struct World {
    signal: f64,
    hidden: f64,
    missed: f64,
    claims_per_answer: usize,
}

struct Measured {
    wrong: f64,
    certified: f64,
    lowest_risk: f64,
    highest_risk: f64,
}

fn normal(rng: &mut fastrand::Rng) -> f64 {
    let radius = (-2.0 * (1.0 - rng.f64()).ln()).sqrt();
    radius * (std::f64::consts::TAU * rng.f64()).cos()
}

fn claim(world: World, model: Model, rng: &mut fastrand::Rng) -> Sentence {
    let mut raw: Vec<f64> = (0..PASSAGES).map(|_| normal(rng)).collect();
    let contradicting = (rng.f64() < PRIOR).then(|| {
        let at = rng.usize(..PASSAGES);
        if rng.f64() >= world.hidden {
            raw[at] += world.signal;
        }
        at
    });
    let scores = standardize(&raw).unwrap();
    let reading = model.reading(&scores, BUDGET).unwrap();
    let seen = contradicting.filter(|_| rng.f64() >= world.missed);
    let flags: Vec<bool> = (0..PASSAGES)
        .map(|p| seen == Some(p) || rng.f64() < FALSE_FLAG)
        .collect();
    let sentence = reading.calibration_sentence(|p| flags[p], contradicting.is_some());
    let threshold = 0.95;
    let live = reading.check(threshold, |p| flags[p]);
    assert_eq!(
        matches!(live, CorpusVerdict::Certified { .. }),
        sentence.support >= threshold
    );
    sentence
}

fn answers(world: World, model: Model, count: usize, rng: &mut fastrand::Rng) -> Vec<Answer> {
    (0..count)
        .map(|_| Answer {
            sentences: (0..world.claims_per_answer)
                .map(|_| claim(world, model, rng))
                .collect(),
        })
        .collect()
}

fn true_risk(population: &[Answer], threshold: f64) -> f64 {
    let outcomes: Vec<bool> = population
        .iter()
        .filter_map(|a| a.outcome(threshold))
        .collect();
    outcomes.iter().filter(|&&wrong| wrong).count() as f64 / outcomes.len().max(1) as f64
}

fn controls() -> [ControlTier; 2] {
    ["synthetic", "natural"].map(|name| ControlTier {
        name: name.into(),
        batches: vec![ControlBatch {
            controls: 100,
            missed: 0,
            sentences: 800,
        }],
    })
}

fn pilot(world: World, model: Model, rng: &mut fastrand::Rng) -> ThresholdGrid {
    let support: Vec<f64> = answers(world, model, PILOT, rng)
        .iter()
        .map(|a| a.sentences.iter().map(|s| s.support).fold(0.0, f64::max))
        .collect();
    pilot_grid(Plan::certified(), &support, SAMPLED, 0.04)
        .unwrap()
        .unwrap()
}

fn measure(world: World, seed: u64) -> Measured {
    let rng = &mut fastrand::Rng::with_seed(seed);
    let model = Model::new(world.signal, PRIOR).unwrap();
    let grid = pilot(world, model, rng);
    let population = answers(world, model, POPULATION, rng);
    let plan = Plan::certified();
    let tiers = controls();
    let (mut wrong, mut certified) = (0, 0);
    for _ in 0..TRIALS {
        let sample: Vec<Answer> = (0..SAMPLED)
            .map(|_| population[rng.usize(..POPULATION)].clone())
            .collect();
        let result = certify(plan, &grid, &sample, &tiers).unwrap();
        if let Verdict::Certified { step, .. } = result.verdict {
            certified += 1;
            wrong += usize::from(true_risk(&population, step.threshold) > plan.alpha);
        }
    }
    let risks: Vec<f64> = grid
        .points()
        .iter()
        .map(|&t| true_risk(&population, t))
        .collect();
    Measured {
        wrong: wrong as f64 / TRIALS as f64,
        certified: certified as f64 / TRIALS as f64,
        lowest_risk: risks.iter().copied().fold(1.0, f64::min),
        highest_risk: risks.iter().copied().fold(0.0, f64::max),
    }
}

#[test]
fn certifies_and_stays_covered_when_reading_works() {
    let measured = measure(
        World {
            signal: STRONG,
            hidden: 0.0,
            missed: 0.0,
            claims_per_answer: 1,
        },
        1,
    );
    assert!(measured.wrong <= 0.05, "wrong {}", measured.wrong);
    assert!(
        measured.certified >= 0.9,
        "certified {}",
        measured.certified
    );
}

#[test]
fn stays_covered_where_some_thresholds_break_the_limit() {
    let measured = measure(
        World {
            signal: WEAK,
            hidden: 0.0,
            missed: 0.0,
            claims_per_answer: 1,
        },
        2,
    );
    assert!(
        measured.lowest_risk <= 0.05,
        "lowest {}",
        measured.lowest_risk
    );
    assert!(
        measured.highest_risk > 0.05,
        "highest {}",
        measured.highest_risk
    );
    assert!(measured.wrong <= 0.05, "wrong {}", measured.wrong);
}

#[test]
fn never_certifies_beyond_delta_when_no_threshold_is_safe() {
    let measured = measure(
        World {
            signal: WEAK,
            hidden: 0.3,
            missed: 0.05,
            claims_per_answer: 1,
        },
        3,
    );
    assert!(
        measured.lowest_risk > 0.05,
        "lowest {}",
        measured.lowest_risk
    );
    assert!(measured.wrong <= 0.05, "wrong {}", measured.wrong);
}

#[test]
fn covers_the_answer_when_it_holds_several_claims() {
    let measured = measure(
        World {
            signal: STRONG,
            hidden: 0.0,
            missed: 0.02,
            claims_per_answer: 3,
        },
        4,
    );
    assert!(
        measured.lowest_risk <= 0.05,
        "lowest {}",
        measured.lowest_risk
    );
    assert!(measured.wrong <= 0.05, "wrong {}", measured.wrong);
}
