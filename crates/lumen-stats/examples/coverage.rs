use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use fastrand::Rng;
use lumen_stats::{
    Answer, Certificate, ConfidenceSequence, ControlBatch, ControlTier, EProcess, Plan, Sentence,
    Stratum, ThresholdGrid, Verdict, certify, certify_strata, cp_upper,
};
use serde_json::{Value, json};

const GRID: [f64; 10] = [0.95, 0.90, 0.85, 0.80, 0.75, 0.70, 0.65, 0.60, 0.55, 0.50];
const CALIBRATED: usize = 4;
const DIP: usize = 2;
const POPULATION: usize = 50_000;
const CLUSTER_SIZE: usize = 25;
const PLANNED_ERRORS: u64 = 2;
const BASE_SEED: u64 = 20_261_124;
const STREAM_LENGTH: usize = 1_000;
const CANDIDATES: usize = 400;

type Outcome<T> = Result<T, Box<dyn Error>>;

#[derive(Clone, Copy)]
struct Preset {
    name: &'static str,
    plan: Plan,
    controls: u64,
    false_flag: f64,
}

fn presets() -> [Preset; 2] {
    [
        Preset {
            name: "certified",
            plan: Plan::certified(),
            controls: 100,
            false_flag: 0.002,
        },
        Preset {
            name: "high",
            plan: Plan::high(),
            controls: 300,
            false_flag: 0.0005,
        },
    ]
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Informative,
    Correlated,
    Null,
    Dip,
}

impl Shape {
    fn name(self) -> &'static str {
        match self {
            Self::Informative => "informative",
            Self::Correlated => "within-answer correlated",
            Self::Null => "null",
            Self::Dip => "dip",
        }
    }
}

#[derive(Clone, Copy)]
enum Review {
    Clean,
    Independent,
    Correlated,
    Flat(f64),
}

impl Review {
    fn name(self) -> String {
        match self {
            Self::Clean => "none".into(),
            Self::Independent => "independent".into(),
            Self::Correlated => "correlated".into(),
            Self::Flat(rate) => format!("flat {rate}"),
        }
    }

    fn joint_miss(self) -> f64 {
        match self {
            Self::Clean => 0.0,
            Self::Independent => 0.05,
            Self::Correlated => 0.10,
            Self::Flat(rate) => rate,
        }
    }

    fn missed(self, hard: bool, rng: &mut Rng) -> bool {
        match self {
            Self::Clean => false,
            Self::Independent => {
                let each = 0.05_f64.sqrt();
                rng.f64() < each && rng.f64() < each
            }
            Self::Correlated => rng.f64() < if hard { 0.4 } else { 0.025 },
            Self::Flat(rate) => rng.f64() < rate,
        }
    }
}

#[derive(Clone, Copy)]
struct Truth {
    support: f64,
    unsupported: bool,
}

struct Draw {
    support: f64,
    u: f64,
    v: f64,
    latent: f64,
}

struct Population {
    answers: Vec<Vec<Truth>>,
    risk: [f64; 10],
    first_share: f64,
    mean_shown: f64,
}

impl Population {
    fn new(answers: Vec<Vec<Truth>>) -> Self {
        let risk = GRID.map(|t| risk_at(&answers, t));
        let released = answers.iter().filter(|a| shows(a, GRID[0])).count();
        let loosest = GRID[GRID.len() - 1];
        let (shown_answers, shown) = answers.iter().fold((0_usize, 0_usize), |(r, s), a| {
            let count = a.iter().filter(|x| x.support >= loosest).count();
            (r + usize::from(count > 0), s + count)
        });
        Self {
            first_share: released as f64 / answers.len() as f64,
            mean_shown: shown as f64 / shown_answers as f64,
            answers,
            risk,
        }
    }
}

fn shows(answer: &[Truth], t: f64) -> bool {
    answer.iter().any(|s| s.support >= t)
}

fn risk_at(answers: &[Vec<Truth>], t: f64) -> f64 {
    let (released, wrong) = answers.iter().fold((0_usize, 0_usize), |(r, w), a| {
        let error = a.iter().any(|s| s.support >= t && s.unsupported);
        (r + usize::from(shows(a, t)), w + usize::from(error))
    });
    wrong as f64 / released as f64
}

fn normal(rng: &mut Rng) -> f64 {
    let radius = (-2.0 * (1.0 - rng.f64()).ln()).sqrt();
    radius * (std::f64::consts::TAU * rng.f64()).cos()
}

fn phi(x: f64) -> f64 {
    let z = x.abs() / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.5 * z);
    let poly = [
        -1.265_512_23,
        1.000_023_68,
        0.374_091_96,
        0.096_784_18,
        -0.186_288_06,
        0.278_868_07,
        -1.135_203_98,
        1.488_515_87,
        -0.822_152_23,
        0.170_872_77,
    ]
    .iter()
    .rev()
    .fold(0.0, |acc, c| c + t * acc);
    let tail = 0.5 * t * (-z * z + poly).exp();
    if x >= 0.0 { 1.0 - tail } else { tail }
}

fn draws(shape: Shape, rng: &mut Rng) -> Vec<Vec<Draw>> {
    let mut out = Vec::with_capacity(POPULATION);
    if shape == Shape::Correlated {
        for _ in 0..POPULATION / CLUSTER_SIZE {
            let difficulty = 0.5 * normal(rng);
            for _ in 0..CLUSTER_SIZE {
                let latent = difficulty + 0.5 * normal(rng);
                let answer = (0..rng.usize(1..=5))
                    .map(|_| Draw {
                        support: phi(-latent + 0.5 * normal(rng)),
                        u: 0.0,
                        v: 0.0,
                        latent: latent + 0.7 * normal(rng),
                    })
                    .collect();
                out.push(answer);
            }
        }
        return out;
    }
    for _ in 0..POPULATION {
        let answer = (0..rng.usize(1..=5))
            .map(|_| Draw {
                support: rng.f64(),
                u: rng.f64(),
                v: rng.f64(),
                latent: 0.0,
            })
            .collect();
        out.push(answer);
    }
    out
}

fn label(draws: &[Vec<Draw>], unsupported: impl Fn(&Draw) -> bool) -> Vec<Vec<Truth>> {
    draws
        .iter()
        .map(|a| {
            a.iter()
                .map(|d| Truth {
                    support: d.support,
                    unsupported: unsupported(d),
                })
                .collect()
        })
        .collect()
}

fn calibrate(
    mut lo: f64,
    mut hi: f64,
    rising: bool,
    target: f64,
    risk: impl Fn(f64) -> f64,
) -> f64 {
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if (risk(mid) <= target) == rising {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if rising { lo } else { hi }
}

fn informative(beta: f64) -> impl Fn(&Draw) -> bool {
    move |d| d.u < (beta * (1.0 - d.support).powi(3)).min(1.0)
}

fn population(shape: Shape, alpha: f64, rng: &mut Rng) -> Population {
    let d = draws(shape, rng);
    let at = |index: usize, f: &dyn Fn(&Draw) -> bool| risk_at(&label(&d, f), GRID[index]);
    let beta = || {
        calibrate(0.0, 1_000.0, true, alpha, |b| {
            at(CALIBRATED, &informative(b))
        })
    };
    match shape {
        Shape::Informative => Population::new(label(&d, informative(beta()))),
        Shape::Correlated => {
            let above = |theta: f64| move |x: &Draw| x.latent > theta;
            let theta = calibrate(-5.0, 10.0, false, alpha, |t| at(CALIBRATED, &above(t)));
            Population::new(label(&d, above(theta)))
        }
        Shape::Dip => {
            let base = informative(beta());
            let dipped = |eps: f64| {
                let base = &base;
                move |x: &Draw| base(x) || ((0.85..0.90).contains(&x.support) && x.v < eps)
            };
            let eps = calibrate(0.0, 1.0, true, 1.5 * alpha, |e| at(DIP, &dipped(e)));
            Population::new(label(&d, dipped(eps)))
        }
        Shape::Null => null_population(&d, alpha),
    }
}

fn null_population(d: &[Vec<Draw>], alpha: f64) -> Population {
    let rate = 1.01 * alpha;
    let top = |a: &Vec<Draw>| a.iter().map(|x| x.support).fold(0.0, f64::max);
    let mut order: Vec<usize> = (0..d.len()).collect();
    order.sort_by(|&i, &j| top(&d[j]).total_cmp(&top(&d[i])));
    let mut wrong = vec![false; d.len()];
    for (rank, &i) in order.iter().enumerate() {
        wrong[i] = ((rank + 1) as f64 * rate).ceil() > (rank as f64 * rate).ceil();
    }
    let answers = d
        .iter()
        .zip(&wrong)
        .map(|(a, &w)| {
            a.iter()
                .map(|x| Truth {
                    support: x.support,
                    unsupported: w,
                })
                .collect()
        })
        .collect();
    Population::new(answers)
}

fn review(truth: &[Truth], reviewers: Review, false_flag: f64, rng: &mut Rng) -> Answer {
    let hard = rng.f64() < 0.2;
    let union_flag = 1.0 - (1.0 - false_flag).powi(2);
    let sentences = truth
        .iter()
        .map(|t| Sentence {
            support: t.support,
            flagged: if t.unsupported {
                !reviewers.missed(hard, rng)
            } else {
                rng.f64() < union_flag
            },
        })
        .collect();
    Answer { sentences }
}

struct Draft<'a> {
    population: &'a Population,
    reviewers: Review,
    false_flag: f64,
    size: u64,
    clustered: bool,
}

fn sample(draft: &Draft, rng: &mut Rng) -> Vec<Answer> {
    let answers = &draft.population.answers;
    let size = draft.size as usize;
    let mut out = Vec::with_capacity(size + CLUSTER_SIZE);
    while out.len() < size {
        let picks = if draft.clustered {
            let start = rng.usize(..answers.len() / CLUSTER_SIZE) * CLUSTER_SIZE;
            start..start + CLUSTER_SIZE
        } else {
            let i = rng.usize(..answers.len());
            i..i + 1
        };
        for i in picks {
            out.push(review(&answers[i], draft.reviewers, draft.false_flag, rng));
        }
    }
    out
}

fn tiers(controls: u64, miss: f64, answers: &[Answer], rng: &mut Rng) -> [ControlTier; 2] {
    let sentences: u64 = answers.iter().map(|a| a.sentences.len() as u64).sum();
    [("synthetic", miss / 2.0), ("natural", miss)].map(|(name, rate)| ControlTier {
        name: name.into(),
        batches: vec![ControlBatch {
            controls,
            missed: (0..controls).filter(|_| rng.f64() < rate).count() as u64,
            sentences: controls + sentences / 2,
        }],
    })
}

fn run_rng(seed: u64, run: usize) -> Rng {
    Rng::with_seed(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ run as u64)
}

fn chosen(certificate: &Certificate) -> Option<usize> {
    match certificate.verdict {
        Verdict::Certified { step, .. } => GRID.iter().position(|&t| t == step.threshold),
        Verdict::NotCertifiable { .. } => None,
    }
}

#[derive(Default)]
struct Tally {
    runs: u64,
    failures: u64,
    certified: u64,
    decisions: u64,
    chosen: Vec<f64>,
    past_dip: u64,
    target: f64,
}

impl Tally {
    fn record(&mut self, certificate: &Certificate, population: &Population, alpha: f64) -> bool {
        self.decisions += 1;
        self.target += certificate.target;
        let Some(index) = chosen(certificate) else {
            return false;
        };
        self.certified += 1;
        self.chosen.push(GRID[index]);
        self.past_dip += u64::from(index >= DIP);
        population.risk[index] > alpha
    }

    fn median(&self) -> Option<f64> {
        let mut taus = self.chosen.clone();
        taus.sort_by(f64::total_cmp);
        taus.get(taus.len() / 2).copied()
    }

    fn row(&self, delta: f64) -> Outcome<Value> {
        let noncoverage = self.failures as f64 / self.runs as f64;
        let upper = cp_upper(self.failures, self.runs, 0.001)?;
        Ok(json!({
            "runs": self.runs,
            "failures": self.failures,
            "noncoverage": noncoverage,
            "noncoverage_upper_999": upper,
            "passes_coverage": upper <= delta,
            "certification_rate": self.certified as f64 / self.decisions as f64,
            "median_tau": self.median(),
            "certified_past_dip": self.past_dip as f64 / self.decisions as f64,
            "mean_target": self.target / self.decisions as f64,
        }))
    }
}

struct Single {
    shape: Shape,
    reviewers: Review,
    tier_miss: f64,
    clustered: bool,
}

fn planned(preset: &Preset, plan: Plan, first_share: f64, tier_miss: f64) -> Outcome<(f64, u64)> {
    let controls = preset.controls;
    let missed = (tier_miss * controls as f64).round() as u64;
    let assumed = cp_upper(missed, controls, plan.delta / 4.0)?;
    let size = plan.sample_size(first_share, PLANNED_ERRORS, assumed)?;
    Ok((assumed, size))
}

fn floor_check(preset: &Preset, population: &Population, assumed: f64) -> (f64, f64) {
    let floor = 1.0 - (1.0 - preset.false_flag).powf(2.0 * population.mean_shown);
    (floor, 0.3 * preset.plan.alpha * (1.0 - assumed))
}

fn run_single(preset: &Preset, setting: &Single, seed: u64, runs: usize) -> Outcome<Value> {
    let plan = preset.plan;
    let population = population(setting.shape, plan.alpha, &mut Rng::with_seed(seed));
    let (assumed, size) = planned(preset, plan, population.first_share, setting.tier_miss)?;
    let (floor, limit) = floor_check(preset, &population, assumed);
    let draft = Draft {
        population: &population,
        reviewers: setting.reviewers,
        false_flag: preset.false_flag,
        size,
        clustered: setting.clustered,
    };
    let grid = ThresholdGrid::new(GRID.to_vec())?;
    let mut tally = Tally::default();
    if floor <= limit {
        for run in 0..runs {
            let mut rng = run_rng(seed, run);
            let answers = sample(&draft, &mut rng);
            let tiers = tiers(preset.controls, setting.tier_miss, &answers, &mut rng);
            let certificate = certify(plan, &grid, &answers, &tiers)?;
            tally.runs += 1;
            tally.failures += u64::from(tally.record(&certificate, &population, plan.alpha));
        }
    }
    let mut row = tally.row(plan.delta)?;
    row["population"] = json!({
        "risk": population.risk,
        "first_share": population.first_share,
        "mean_shown": population.mean_shown,
    });
    row["n_total"] = json!(size);
    row["assumed_miss"] = json!(assumed);
    row["false_flag_floor"] = json!(floor);
    row["floor_limit"] = json!(limit);
    row["design_error"] = json!(floor > limit);
    Ok(row)
}

fn run_mondrian(preset: &Preset, seed: u64, runs: usize) -> Outcome<Value> {
    let shapes = [Shape::Informative, Shape::Correlated, Shape::Null];
    let plan = Plan::new(preset.plan.alpha, preset.plan.delta / shapes.len() as f64)?;
    let populations: Vec<Population> = shapes
        .iter()
        .enumerate()
        .map(|(k, &s)| population(s, plan.alpha, &mut Rng::with_seed(seed * 10 + k as u64)))
        .collect();
    let mut sizes = Vec::new();
    for p in &populations {
        sizes.push(planned(preset, plan, p.first_share, 0.0)?.1);
    }
    let grid = ThresholdGrid::new(GRID.to_vec())?;
    let mut tally = Tally::default();
    for run in 0..runs {
        let mut rng = run_rng(seed, run);
        let mut strata = Vec::with_capacity(shapes.len());
        for (k, (p, &size)) in populations.iter().zip(&sizes).enumerate() {
            let draft = Draft {
                population: p,
                reviewers: Review::Clean,
                false_flag: preset.false_flag,
                size,
                clustered: false,
            };
            let answers = sample(&draft, &mut rng);
            let tiers = tiers(preset.controls, 0.0, &answers, &mut rng);
            strata.push(Stratum {
                name: shapes[k].name().into(),
                answers,
                tiers,
            });
        }
        let certificates = certify_strata(preset.plan, &grid, &strata, true)?;
        let mut wrong = false;
        for ((_, certificate), p) in certificates.iter().zip(&populations) {
            wrong |= tally.record(certificate, p, plan.alpha);
        }
        tally.runs += 1;
        tally.failures += u64::from(wrong);
    }
    let mut row = tally.row(preset.plan.delta)?;
    row["n_total"] = json!(sizes);
    Ok(row)
}

fn run_sentence_contrast(seed: u64, runs: usize) -> Outcome<Value> {
    let plan = Plan::certified();
    let population = population(Shape::Correlated, plan.alpha, &mut Rng::with_seed(seed));
    let preset = presets()[0];
    let (_, size) = planned(&preset, plan, population.first_share, 0.0)?;
    let t = GRID[CALIBRATED];
    let (shown, unsupported) = population
        .answers
        .iter()
        .flatten()
        .fold((0, 0), |(s, u), x| {
            let visible = x.support >= t;
            (
                s + usize::from(visible),
                u + usize::from(visible && x.unsupported),
            )
        });
    let sentence_rate = unsupported as f64 / shown as f64;
    let answer_risk = population.risk[CALIBRATED];
    let draft = Draft {
        population: &population,
        reviewers: Review::Clean,
        false_flag: 0.0,
        size,
        clustered: false,
    };
    let (mut sentence_misses, mut answer_misses) = (0_u64, 0_u64);
    for run in 0..runs {
        let answers = sample(&draft, &mut run_rng(seed, run));
        let visible = || {
            answers
                .iter()
                .flat_map(|a| &a.sentences)
                .filter(|s| s.support >= t)
        };
        let (n, k) = (
            visible().count() as u64,
            visible().filter(|s| s.flagged).count() as u64,
        );
        sentence_misses += u64::from(cp_upper(k, n, plan.delta)? < sentence_rate);
        let released: Vec<&Answer> = answers
            .iter()
            .filter(|a| a.sentences.iter().any(|s| s.support >= t))
            .collect();
        let errors = released
            .iter()
            .filter(|a| a.sentences.iter().any(|s| s.support >= t && s.flagged))
            .count() as u64;
        answer_misses +=
            u64::from(cp_upper(errors, released.len() as u64, plan.delta)? < answer_risk);
    }
    let runs = runs as u64;
    Ok(json!({
        "runs": runs,
        "n_total": size,
        "threshold": t,
        "true_sentence_rate": sentence_rate,
        "true_answer_risk": answer_risk,
        "sentence_noncoverage": sentence_misses as f64 / runs as f64,
        "sentence_noncoverage_upper_999": cp_upper(sentence_misses, runs, 0.001)?,
        "answer_noncoverage": answer_misses as f64 / runs as f64,
        "answer_noncoverage_upper_999": cp_upper(answer_misses, runs, 0.001)?,
        "delta": plan.delta,
    }))
}

fn alarm_time(null_mean: f64, delta: f64, flag_rate: f64, rng: &mut Rng) -> Outcome<Option<usize>> {
    let mut process = EProcess::new(null_mean, delta)?;
    for t in 1..=STREAM_LENGTH {
        process.observe(f64::from(u8::from(rng.f64() < flag_rate)))?;
        if process.alarm() {
            return Ok(Some(t));
        }
    }
    Ok(None)
}

fn run_e_process(preset: &Preset, seed: u64, streams: usize) -> Outcome<Value> {
    let (alpha, delta, f) = (preset.plan.alpha, preset.plan.delta, preset.false_flag);
    let null_mean = alpha + 1.0 - (1.0 - f).powi(10);
    let correct_flag = 1.0 - (1.0 - f).powi(6);
    let flag_rate = |p: f64| p + (1.0 - p) * correct_flag;
    let mut false_alarms = 0_u64;
    let mut times = Vec::new();
    for s in 0..streams {
        let mut rng = run_rng(seed, s);
        false_alarms +=
            u64::from(alarm_time(null_mean, delta, flag_rate(alpha), &mut rng)?.is_some());
        if let Some(t) = alarm_time(null_mean, delta, flag_rate(2.0 * alpha), &mut rng)? {
            times.push(t);
        }
    }
    times.sort_unstable();
    let streams = streams as u64;
    Ok(json!({
        "streams": streams,
        "stream_length": STREAM_LENGTH,
        "null_mean": null_mean,
        "false_alarm_rate": false_alarms as f64 / streams as f64,
        "false_alarm_upper_999": cp_upper(false_alarms, streams, 0.001)?,
        "delta": delta,
        "alarm_rate_at_2alpha": times.len() as f64 / streams as f64,
        "median_labels_to_alarm_at_2alpha": times.get(times.len() / 2),
    }))
}

fn run_confidence_sequence(mean: f64, seed: u64, runs: usize) -> Outcome<Value> {
    let delta = 0.05;
    let (mut misses, mut width) = (0_u64, 0.0);
    for run in 0..runs {
        let mut rng = run_rng(seed, run);
        let mut sequence = ConfidenceSequence::new(delta, CANDIDATES)?;
        let mut missed = false;
        for _ in 0..STREAM_LENGTH {
            sequence.observe(f64::from(u8::from(rng.f64() < mean)))?;
            let (lower, upper) = sequence.interval();
            missed |= mean < lower || mean > upper;
        }
        let (lower, upper) = sequence.interval();
        width += upper - lower;
        misses += u64::from(missed);
    }
    let runs = runs as u64;
    Ok(json!({
        "mean": mean,
        "runs": runs,
        "steps": STREAM_LENGTH,
        "miscoverage": misses as f64 / runs as f64,
        "miscoverage_upper_999": cp_upper(misses, runs, 0.001)?,
        "delta": delta,
        "mean_final_width": width / runs as f64,
    }))
}

struct Args {
    runs: usize,
    out: PathBuf,
}

fn args() -> Outcome<Args> {
    let mut parsed = Args {
        runs: 10_000,
        out: PathBuf::from("benchmarks/stats-coverage"),
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let value = it.next().ok_or(format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--runs" => parsed.runs = value.parse()?,
            "--out" => parsed.out = value.into(),
            _ => return Err(format!("unknown flag {flag}").into()),
        }
    }
    Ok(parsed)
}

fn commit() -> String {
    Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map_or_else(|| "unknown".into(), |s| s.trim().to_string())
}

fn timed(row: Outcome<Value>, start: Instant) -> Outcome<Value> {
    let mut row = row?;
    row["wall_seconds"] = json!(start.elapsed().as_secs_f64());
    Ok(row)
}

struct Named {
    name: String,
    preset: Preset,
    acceptance: bool,
    shape: Option<Shape>,
    reviewers: Option<Review>,
    single: Option<Single>,
}

fn settings() -> Vec<Named> {
    let mut out = Vec::new();
    let single = |shape, reviewers: Review, tier_miss, clustered| Single {
        shape,
        reviewers,
        tier_miss,
        clustered,
    };
    for preset in presets() {
        for shape in [Shape::Informative, Shape::Correlated, Shape::Null] {
            for reviewers in [Review::Clean, Review::Independent, Review::Correlated] {
                out.push(Named {
                    name: format!("{} / {} / {}", preset.name, shape.name(), reviewers.name()),
                    preset,
                    acceptance: true,
                    shape: Some(shape),
                    reviewers: Some(reviewers),
                    single: Some(single(shape, reviewers, reviewers.joint_miss(), false)),
                });
            }
        }
    }
    for preset in presets() {
        out.push(Named {
            name: format!("{} / dip / none", preset.name),
            preset,
            acceptance: true,
            shape: Some(Shape::Dip),
            reviewers: Some(Review::Clean),
            single: Some(single(Shape::Dip, Review::Clean, 0.0, false)),
        });
    }
    let certified = presets()[0];
    out.push(Named {
        name: "certified / mondrian x3 / none".into(),
        preset: certified,
        acceptance: true,
        shape: None,
        reviewers: Some(Review::Clean),
        single: None,
    });
    out.push(Named {
        name: "certified / informative / assumption broken (joint 20%, tiers 5%)".into(),
        preset: certified,
        acceptance: false,
        shape: Some(Shape::Informative),
        reviewers: Some(Review::Flat(0.2)),
        single: Some(single(Shape::Informative, Review::Flat(0.2), 0.05, false)),
    });
    out.push(Named {
        name: "certified / within-answer correlated / cluster-sampled batch".into(),
        preset: certified,
        acceptance: false,
        shape: Some(Shape::Correlated),
        reviewers: Some(Review::Clean),
        single: Some(single(Shape::Correlated, Review::Clean, 0.0, true)),
    });
    out
}

fn main() -> Outcome<()> {
    let args = args()?;
    let total = Instant::now();
    let mut rows = Vec::new();
    for (index, setting) in settings().into_iter().enumerate() {
        let seed = BASE_SEED + index as u64;
        let start = Instant::now();
        let result = match &setting.single {
            Some(single) => run_single(&setting.preset, single, seed, args.runs),
            None => run_mondrian(&setting.preset, seed, args.runs),
        };
        let mut row = timed(result, start)?;
        row["name"] = json!(setting.name);
        row["seed"] = json!(seed);
        row["acceptance"] = json!(setting.acceptance);
        row["preset"] = json!(setting.preset.name);
        row["population_shape"] = json!(setting.shape.map(Shape::name));
        row["reviewer_misses"] = json!(setting.reviewers.map(Review::name));
        row["delta"] = json!(setting.preset.plan.delta);
        eprintln!(
            "{} {:.1}s",
            setting.name,
            row["wall_seconds"].as_f64().unwrap_or(0.0)
        );
        rows.push(row);
    }
    let seed = BASE_SEED + 100;
    let start = Instant::now();
    let contrast = timed(run_sentence_contrast(seed, args.runs), start)?;
    let mut e_processes = Vec::new();
    for (k, preset) in presets().iter().enumerate() {
        let start = Instant::now();
        let mut row = timed(run_e_process(preset, seed + 1 + k as u64, args.runs), start)?;
        row["preset"] = json!(preset.name);
        e_processes.push(row);
    }
    let mut sequences = Vec::new();
    for (k, mean) in [0.0, 0.01, 0.3].into_iter().enumerate() {
        let start = Instant::now();
        let runs = (args.runs / 10).max(1);
        sequences.push(timed(
            run_confidence_sequence(mean, seed + 10 + k as u64, runs),
            start,
        )?);
    }
    let verdict = verdict(&rows);
    let report = json!({
        "commit": commit(),
        "runs": args.runs,
        "grid": GRID,
        "population_size": POPULATION,
        "settings": rows,
        "sentence_unit_contrast": contrast,
        "e_process": e_processes,
        "confidence_sequence": sequences,
        "verdict": verdict,
        "total_wall_seconds": total.elapsed().as_secs_f64(),
    });
    fs::create_dir_all(&args.out)?;
    fs::write(
        args.out.join("results.json"),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    fs::write(args.out.join("results.md"), markdown(&report)?)?;
    eprintln!("{}", report["verdict"]);
    Ok(())
}

fn verdict(rows: &[Value]) -> Value {
    let acceptance = || rows.iter().filter(|r| r["acceptance"] == json!(true));
    let flag = |r: &Value, key: &str| r[key].as_bool().unwrap_or(false);
    let rate = |r: &Value| r["certification_rate"].as_f64().unwrap_or(0.0);
    let coverage = acceptance().all(|r| flag(r, "passes_coverage") && !flag(r, "design_error"));
    let powered = acceptance()
        .filter(|r| {
            r["reviewer_misses"] == json!("none")
                && matches!(
                    r["population_shape"].as_str(),
                    Some("informative" | "within-answer correlated")
                )
        })
        .all(|r| rate(r) >= 0.5);
    let informative = acceptance()
        .filter(|r| r["population_shape"] != json!("null"))
        .all(|r| rate(r) >= 0.05);
    json!({
        "coverage_rule": coverage,
        "power_rule": powered,
        "no_uninformative_setting": informative,
        "accepted": coverage && powered && informative,
    })
}

fn pct(v: &Value) -> String {
    v.as_f64()
        .map_or_else(|| "–".into(), |x| format!("{:.2}%", 100.0 * x))
}

fn num(v: &Value, digits: usize) -> String {
    v.as_f64()
        .map_or_else(|| "–".into(), |x| format!("{x:.digits$}"))
}

fn markdown(report: &Value) -> Outcome<String> {
    let mut out = String::new();
    writeln!(out, "# Certificate coverage simulation\n")?;
    writeln!(
        out,
        "Commit `{}`, {} runs per setting, population {} answers, total wall time {:.0} s. Constructed populations, measured coverage.\n",
        report["commit"].as_str().unwrap_or("unknown"),
        report["runs"],
        report["population_size"],
        report["total_wall_seconds"].as_f64().unwrap_or(0.0)
    )?;
    writeln!(out, "Verdict: `{}`\n", report["verdict"])?;
    writeln!(out, "## Settings\n")?;
    writeln!(
        out,
        "| Setting | Acceptance | Noncoverage | 99.9% upper | δ | Pass | Certified | Median τ | Past dip | n_total | Mean target | Floor / limit | Wall s |"
    )?;
    writeln!(out, "|---|---|---|---|---|---|---|---|---|---|---|---|---|")?;
    for r in report["settings"].as_array().into_iter().flatten() {
        writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} / {} | {} |",
            r["name"].as_str().unwrap_or(""),
            if r["acceptance"] == json!(true) {
                "yes"
            } else {
                "reported"
            },
            pct(&r["noncoverage"]),
            pct(&r["noncoverage_upper_999"]),
            r["delta"],
            if r["design_error"] == json!(true) {
                "design error"
            } else if r["passes_coverage"] == json!(true) {
                "yes"
            } else {
                "no"
            },
            pct(&r["certification_rate"]),
            num(&r["median_tau"], 2),
            pct(&r["certified_past_dip"]),
            r["n_total"],
            num(&r["mean_target"], 4),
            num(&r["false_flag_floor"], 4),
            num(&r["floor_limit"], 4),
            num(&r["wall_seconds"], 1),
        )?;
    }
    let c = &report["sentence_unit_contrast"];
    writeln!(out, "\n## Sentence-unit contrast\n")?;
    writeln!(
        out,
        "Within-answer correlated, m = 0, f = 0, τ = {}, n_total = {}, {} runs, δ = {}. True sentence error rate {}, true answer risk {}. Sentence-unit Clopper-Pearson noncoverage {} (99.9% upper {}); answer-unit noncoverage {} (99.9% upper {}). Wall {} s.",
        c["threshold"],
        c["n_total"],
        c["runs"],
        c["delta"],
        pct(&c["true_sentence_rate"]),
        pct(&c["true_answer_risk"]),
        pct(&c["sentence_noncoverage"]),
        pct(&c["sentence_noncoverage_upper_999"]),
        pct(&c["answer_noncoverage"]),
        pct(&c["answer_noncoverage_upper_999"]),
        num(&c["wall_seconds"], 1),
    )?;
    writeln!(out, "\n## E-process\n")?;
    writeln!(
        out,
        "| Preset | Streams × length | θ₀ | False alarms at p = α | 99.9% upper | δ | Alarm rate at p = 2α | Median labels to alarm | Wall s |"
    )?;
    writeln!(out, "|---|---|---|---|---|---|---|---|---|")?;
    for r in report["e_process"].as_array().into_iter().flatten() {
        writeln!(
            out,
            "| {} | {} × {} | {} | {} | {} | {} | {} | {} | {} |",
            r["preset"].as_str().unwrap_or(""),
            r["streams"],
            r["stream_length"],
            num(&r["null_mean"], 5),
            pct(&r["false_alarm_rate"]),
            pct(&r["false_alarm_upper_999"]),
            r["delta"],
            pct(&r["alarm_rate_at_2alpha"]),
            r["median_labels_to_alarm_at_2alpha"],
            num(&r["wall_seconds"], 1),
        )?;
    }
    writeln!(out, "\n## Confidence sequence\n")?;
    writeln!(
        out,
        "| Mean | Runs × steps | Time-uniform miscoverage | 99.9% upper | δ | Mean final width | Wall s |"
    )?;
    writeln!(out, "|---|---|---|---|---|---|---|")?;
    for r in report["confidence_sequence"]
        .as_array()
        .into_iter()
        .flatten()
    {
        writeln!(
            out,
            "| {} | {} × {} | {} | {} | {} | {} | {} |",
            r["mean"],
            r["runs"],
            r["steps"],
            pct(&r["miscoverage"]),
            pct(&r["miscoverage_upper_999"]),
            r["delta"],
            num(&r["mean_final_width"], 4),
            num(&r["wall_seconds"], 1),
        )?;
    }
    Ok(out)
}
