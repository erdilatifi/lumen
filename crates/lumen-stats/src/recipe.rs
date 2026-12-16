use crate::binomial::cp_interval;
use crate::calibrate::{
    Labelled, Platt, PlattPrior, brier, em_prevalence, fit_platt, label_shift, venn_abers,
};
use crate::gate::{
    DEFAULT_NOISE, DEFAULT_QUERY_BUDGET, DEFAULT_THRESHOLD, NOISE_FLOOR, Thresholdout,
    mcnemar_one_sided, risk_upper,
};
use crate::{Answer, EProcess, Sentence, StatsError, ThresholdGrid, fixed_sequence};

pub const ALPHA: f64 = 0.05;
pub const DELTA: f64 = 0.05;
pub const DEFAULT_ETA: f64 = 0.005;
const GRID_STEP: f64 = 0.05;
const TESTS: f64 = 3.0;
const EPSILON: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Example {
    pub score: f64,
    pub shipped: bool,
    pub label: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub global_cut: f64,
    pub alpha: f64,
    pub delta: f64,
    pub noise: f64,
    pub eta: f64,
    pub gate_tightening: bool,
    pub threshold: f64,
    pub holdout_noise: f64,
    pub query_budget: u32,
    pub seed: u64,
}

impl Settings {
    pub fn new(global_cut: f64) -> Self {
        Self {
            global_cut,
            alpha: ALPHA,
            delta: DELTA,
            noise: NOISE_FLOOR,
            eta: DEFAULT_ETA,
            gate_tightening: false,
            threshold: DEFAULT_THRESHOLD,
            holdout_noise: DEFAULT_NOISE,
            query_budget: DEFAULT_QUERY_BUDGET,
            seed: 0,
        }
    }

    fn check(&self) -> Result<(), StatsError> {
        for (name, value) in [("global_cut", self.global_cut), ("noise", self.noise)] {
            if !(0.0..=1.0).contains(&value) {
                return Err(StatsError::InvalidArgument { name, value });
            }
        }
        for (name, value) in [("alpha", self.alpha), ("delta", self.delta)] {
            if !(value > 0.0 && value < 1.0) {
                return Err(StatsError::InvalidProbability { name, value });
            }
        }
        for (name, value) in [
            ("eta", self.eta),
            ("threshold", self.threshold),
            ("holdout_noise", self.holdout_noise),
        ] {
            if !(value >= 0.0 && value.is_finite()) {
                return Err(StatsError::InvalidArgument { name, value });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Champion {
    pub cut: f64,
    pub certified: f64,
    pub platt: Platt,
}

impl Champion {
    pub fn shipped(global_cut: f64) -> Self {
        Self {
            cut: global_cut,
            certified: global_cut,
            platt: Platt {
                alpha: 1.0,
                beta: 0.0,
            },
        }
    }
}

pub fn supported(score: f64, shipped: bool, cut: f64, global_cut: f64) -> bool {
    if cut > global_cut {
        shipped && score >= cut
    } else {
        shipped || (score >= cut && score < global_cut)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    pub released: u64,
    pub errors: u64,
    pub wrong: u64,
}

pub fn tally(examples: &[Example], cut: f64, global_cut: f64) -> Tally {
    examples.iter().fold(Tally::default(), |mut t, e| {
        let said = supported(e.score, e.shipped, cut, global_cut);
        t.released += u64::from(said);
        t.errors += u64::from(said && !e.label);
        t.wrong += u64::from(said != e.label);
        t
    })
}

fn rate(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64
    }
}

pub fn certified_cut(examples: &[Example], s: &Settings) -> Result<f64, StatsError> {
    let target = s.alpha - s.noise;
    if target <= 0.0 || examples.is_empty() {
        return Ok(s.global_cut);
    }
    let mut points = vec![s.global_cut];
    let mut next = s.global_cut - GRID_STEP;
    while next > EPSILON {
        points.push(next);
        next -= GRID_STEP;
    }
    if points.len() < 2 {
        return Ok(s.global_cut);
    }
    let answers: Vec<Answer> = examples
        .iter()
        .map(|e| {
            let support = if e.shipped {
                e.score.max(s.global_cut)
            } else if e.score < s.global_cut {
                e.score
            } else {
                0.0
            };
            Answer {
                sentences: vec![Sentence {
                    support: support.clamp(0.0, 1.0),
                    flagged: !e.label,
                }],
            }
        })
        .collect();
    let grid = ThresholdGrid::new(points)?;
    let found = fixed_sequence(&grid, &answers, target, s.delta)?;
    Ok(found
        .chosen()
        .map_or(s.global_cut, |step| step.threshold.min(s.global_cut)))
}

pub fn aci_step(cut: f64, error: bool, floor: f64, s: &Settings) -> f64 {
    let x = if error { 1.0 } else { 0.0 };
    (cut + s.eta * (x - s.alpha)).clamp(floor, 1.0)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drift {
    pub cut: f64,
    pub alarm: Option<usize>,
    pub wealth: f64,
}

pub fn drift(
    stream: &[Example],
    start: f64,
    floor: f64,
    s: &Settings,
) -> Result<Drift, StatsError> {
    let mut process = EProcess::new(s.alpha, s.delta)?;
    let mut cut = start.clamp(floor, 1.0);
    let mut alarm = None;
    for (i, e) in stream.iter().enumerate() {
        let error = supported(e.score, e.shipped, cut, s.global_cut) && !e.label;
        process.observe(f64::from(u8::from(error)))?;
        if process.alarm() {
            alarm = Some(i);
            break;
        }
        cut = aci_step(cut, error, floor, s);
    }
    Ok(Drift {
        cut,
        alarm,
        wealth: process.wealth(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gate {
    pub name: &'static str,
    pub required: bool,
    pub passed: bool,
    pub value: f64,
    pub bound: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GateReport {
    pub kind: &'static str,
    pub gates: Vec<Gate>,
    pub holdout: usize,
    pub query: u32,
    pub passed: bool,
}

impl GateReport {
    fn refused(kind: &'static str, holdout: usize, query: u32, name: &'static str) -> Self {
        Self {
            kind,
            gates: vec![Gate {
                name,
                required: true,
                passed: false,
                value: holdout as f64,
                bound: 0.0,
            }],
            holdout,
            query,
            passed: false,
        }
    }

    fn of(kind: &'static str, holdout: usize, query: u32, gates: Vec<Gate>) -> Self {
        let passed = gates.iter().all(|g| !g.required || g.passed);
        Self {
            kind,
            gates,
            holdout,
            query,
            passed,
        }
    }
}

pub struct Data<'a> {
    pub train: &'a [Example],
    pub holdout: &'a [Example],
    pub stream: &'a [Example],
    pub global: &'a [Labelled],
    pub unlabelled: &'a [f64],
    pub queries_used: u32,
    pub start: f64,
}

fn queryable(kind: &'static str, data: &Data, query: u32, s: &Settings) -> Option<GateReport> {
    if data.holdout.is_empty() {
        Some(GateReport::refused(kind, 0, query, "holdout_missing"))
    } else if query >= s.query_budget {
        Some(GateReport::refused(
            kind,
            data.holdout.len(),
            query,
            "query_budget_spent",
        ))
    } else {
        None
    }
}

pub fn gate_threshold(
    data: &Data,
    champion: f64,
    candidate: f64,
    query: u32,
    s: &Settings,
) -> Result<GateReport, StatsError> {
    const KIND: &str = "threshold";
    if let Some(refused) = queryable(KIND, data, query, s) {
        return Ok(refused);
    }
    let holdout = data.holdout;
    let thresholdout = Thresholdout {
        threshold: s.threshold,
        noise: s.holdout_noise,
        seed: s.seed,
    };
    let delta = s.delta / TESTS;
    let paired = |examples: &[Example]| {
        let c = tally(examples, candidate, s.global_cut);
        let h = tally(examples, champion, s.global_cut);
        let n = examples.len() as u64;
        (
            rate(c.errors, c.released) - rate(h.errors, h.released),
            rate(c.wrong, n) - rate(h.wrong, n),
            c,
        )
    };
    let (train_risk, train_wrong, trained) = paired(data.train);
    let (holdout_risk, holdout_wrong, held) = paired(holdout);
    let risk_change = thresholdout.answer(query, 0, train_risk, holdout_risk);
    let candidate_risk = thresholdout
        .answer(
            query,
            1,
            rate(trained.errors, trained.released),
            rate(held.errors, held.released),
        )
        .clamp(0.0, 1.0);
    let released = held.released;
    let loosens = holdout.iter().any(|e| {
        supported(e.score, e.shipped, candidate, s.global_cut)
            && !supported(e.score, e.shipped, champion, s.global_cut)
    }) || candidate < champion;
    let errors = (candidate_risk * released as f64).round() as u64;
    let upper = risk_upper(errors, released, delta)? + s.noise;
    let (mut wins, mut losses) = (0_u64, 0_u64);
    for e in holdout {
        let c = supported(e.score, e.shipped, candidate, s.global_cut) == e.label;
        let h = supported(e.score, e.shipped, champion, s.global_cut) == e.label;
        wins += u64::from(c && !h);
        losses += u64::from(h && !c);
    }
    let p = mcnemar_one_sided(wins, losses)?;
    let wrong_change = thresholdout.answer(query, 2, train_wrong, holdout_wrong);
    let gates = vec![
        Gate {
            name: "G2_ratchet",
            required: true,
            passed: risk_change <= EPSILON,
            value: risk_change,
            bound: 0.0,
        },
        Gate {
            name: "G3_local_risk",
            required: loosens,
            passed: upper <= s.alpha,
            value: upper,
            bound: s.alpha,
        },
        Gate {
            name: "G4_local_gain",
            required: loosens,
            passed: p < delta,
            value: p,
            bound: delta,
        },
        Gate {
            name: "G4_non_inferiority",
            required: !loosens,
            passed: wrong_change <= EPSILON,
            value: wrong_change,
            bound: 0.0,
        },
    ];
    Ok(GateReport::of(KIND, holdout.len(), query, gates))
}

fn labelled(examples: &[Example]) -> Vec<Labelled> {
    examples
        .iter()
        .map(|e| Labelled {
            score: e.score,
            label: e.label,
        })
        .collect()
}

pub fn gate_calibration(
    data: &Data,
    champion: Platt,
    candidate: Platt,
    query: u32,
    s: &Settings,
) -> Result<GateReport, StatsError> {
    const KIND: &str = "calibration";
    if let Some(refused) = queryable(KIND, data, query, s) {
        return Ok(refused);
    }
    let gain = |examples: &[Example]| {
        let points = labelled(examples);
        brier(champion, &points).unwrap_or(0.0) - brier(candidate, &points).unwrap_or(0.0)
    };
    let thresholdout = Thresholdout {
        threshold: s.threshold / 4.0,
        noise: s.holdout_noise / 4.0,
        seed: s.seed,
    };
    let value = thresholdout.answer(query, 3, gain(data.train), gain(data.holdout));
    let gates = vec![Gate {
        name: "G4_brier_gain",
        required: true,
        passed: value > EPSILON,
        value,
        bound: 0.0,
    }];
    Ok(GateReport::of(KIND, data.holdout.len(), query, gates))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub champion: Champion,
    pub certified: f64,
    pub candidate_cut: f64,
    pub drift: Drift,
    pub rolled_back: bool,
    pub promoted_cut: bool,
    pub promoted_platt: bool,
    pub cut_report: Option<GateReport>,
    pub platt_report: Option<GateReport>,
    pub queries_used: u32,
    pub prevalence: Option<f64>,
    pub display: Platt,
    pub interval: Option<(f64, f64)>,
    pub risk_interval: Option<(f64, f64)>,
}

pub fn run(data: &Data, champion: Champion, s: &Settings) -> Result<Outcome, StatsError> {
    s.check()?;
    let prior = PlattPrior::default();
    let pooled = fit_platt(data.global, &prior)?;
    let local = fit_platt(
        &labelled(data.train),
        &PlattPrior {
            mean: pooled,
            sd_alpha: 0.5,
            sd_beta: 0.5,
        },
    )?;
    let certified = certified_cut(data.train, s)?;
    let drift = drift(data.stream, data.start, certified.min(data.start), s)?;
    let mut next = champion;
    next.certified = certified;
    let mut queries = data.queries_used;
    let mut cut_report = None;
    let mut promoted_cut = false;
    let rolled_back = drift.alarm.is_some();
    let candidate_cut = if rolled_back {
        s.global_cut.max(certified)
    } else {
        drift.cut.max(certified)
    };
    if rolled_back {
        promoted_cut = candidate_cut != champion.cut;
        next.cut = candidate_cut;
    } else if (candidate_cut - champion.cut).abs() > EPSILON {
        if candidate_cut > champion.cut && !s.gate_tightening {
            next.cut = candidate_cut;
            promoted_cut = true;
        } else if candidate_cut < champion.cut && s.alpha - s.noise <= 0.0 {
            cut_report = Some(GateReport::of(
                "threshold",
                data.holdout.len(),
                queries,
                vec![Gate {
                    name: "G3_noise_charge",
                    required: true,
                    passed: false,
                    value: s.noise,
                    bound: s.alpha,
                }],
            ));
        } else {
            let report = gate_threshold(data, champion.cut, candidate_cut, queries, s)?;
            queries += u32::from(report.holdout > 0 && report.query < s.query_budget);
            if report.passed {
                next.cut = candidate_cut;
                promoted_cut = true;
            }
            cut_report = Some(report);
        }
    }
    let mut platt_report = None;
    let mut promoted_platt = false;
    let moved =
        (local.alpha - champion.platt.alpha).abs() + (local.beta - champion.platt.beta).abs();
    if !data.train.is_empty() && moved > 1e-3 {
        let report = gate_calibration(data, champion.platt, local, queries, s)?;
        queries += u32::from(report.holdout > 0 && report.query < s.query_budget);
        if report.passed {
            next.platt = local;
            promoted_platt = true;
        }
        platt_report = Some(report);
    }
    let points = labelled(data.train);
    let prevalence = (!data.unlabelled.is_empty() && !points.is_empty()).then(|| {
        let trained = points.iter().filter(|p| p.label).count() as f64 / points.len() as f64;
        let probabilities: Vec<f64> = data
            .unlabelled
            .iter()
            .map(|&x| next.platt.probability(x))
            .collect();
        (em_prevalence(&probabilities, trained), trained)
    });
    let display = prevalence.map_or(next.platt, |(pi, trained)| {
        label_shift(next.platt, pi, trained)
    });
    let interval = venn_abers(&points, next.cut)?;
    let seen = tally(data.stream, next.cut, s.global_cut);
    let risk_interval = if seen.released > 0 {
        Some(cp_interval(seen.errors, seen.released, 1.0 - s.delta)?)
    } else {
        None
    };
    Ok(Outcome {
        champion: next,
        certified,
        candidate_cut,
        drift,
        rolled_back,
        promoted_cut,
        promoted_platt,
        cut_report,
        platt_report,
        queries_used: queries,
        prevalence: prevalence.map(|p| p.0),
        display,
        interval,
        risk_interval,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn example(score: f64, shipped: bool, label: bool) -> Example {
        Example {
            score,
            shipped,
            label,
        }
    }

    fn many(n: usize, score: f64, shipped: bool, label: bool) -> Vec<Example> {
        vec![example(score, shipped, label); n]
    }

    fn data<'a>(train: &'a [Example], holdout: &'a [Example], stream: &'a [Example]) -> Data<'a> {
        Data {
            train,
            holdout,
            stream,
            global: &[],
            unlabelled: &[],
            queries_used: 0,
            start: 0.5,
        }
    }

    #[test]
    fn the_global_cut_leaves_verdicts_as_shipped() {
        for &(score, shipped) in &[(0.1, true), (0.9, false), (0.45, false), (0.55, true)] {
            assert_eq!(supported(score, shipped, 0.5, 0.5), shipped);
        }
        assert!(supported(0.45, false, 0.4, 0.5));
        assert!(!supported(0.9, false, 0.4, 0.5));
        assert!(!supported(0.55, true, 0.6, 0.5));
        assert!(!supported(0.9, false, 0.6, 0.5));
    }

    #[test]
    fn nothing_loosens_while_the_noise_charge_exceeds_the_cap() {
        let good = many(2000, 0.45, false, true);
        let s = Settings::new(0.5);
        assert_eq!(certified_cut(&good, &s).unwrap(), 0.5);
        let quiet = Settings { noise: 0.0, ..s };
        assert!(certified_cut(&good, &quiet).unwrap() < 0.5);
    }

    #[test]
    fn loosening_needs_about_sixty_clean_labels() {
        let quiet = Settings {
            noise: 0.0,
            ..Settings::new(0.5)
        };
        let few = many(20, 0.45, false, true);
        assert_eq!(certified_cut(&few, &quiet).unwrap(), 0.5);
        let enough = many(100, 0.45, false, true);
        assert!(certified_cut(&enough, &quiet).unwrap() < 0.5);
    }

    #[test]
    fn errors_alarm_and_revert_the_cut() {
        let bad = many(200, 0.99, true, false);
        let s = Settings::new(0.5);
        let champion = Champion {
            cut: 0.7,
            ..Champion::shipped(0.5)
        };
        let out = run(&data(&[], &[], &bad), champion, &s).unwrap();
        assert!(out.rolled_back);
        assert_eq!(out.champion.cut, 0.5);
    }

    #[test]
    fn tightening_needs_no_gate_unless_asked() {
        let mut stream = many(2, 0.6, true, false);
        stream.extend(many(30, 0.9, true, true));
        let s = Settings {
            eta: 0.2,
            delta: 0.001,
            ..Settings::new(0.5)
        };
        let out = run(&data(&[], &[], &stream[..2]), Champion::shipped(0.5), &s).unwrap();
        assert!(out.champion.cut > 0.5 && out.promoted_cut);
        assert!(out.cut_report.is_none());
        let gated = Settings {
            gate_tightening: true,
            ..s
        };
        let held = run(
            &data(&[], &[], &stream[..2]),
            Champion::shipped(0.5),
            &gated,
        )
        .unwrap();
        assert_eq!(held.champion.cut, 0.5);
        assert!(!held.cut_report.unwrap().passed);
    }

    #[test]
    fn unshipped_claims_above_the_shipped_cut_never_count_as_released() {
        let mut examples = many(400, 0.9, false, true);
        examples.extend(many(5, 0.47, false, false));
        let quiet = Settings {
            noise: 0.0,
            ..Settings::new(0.5)
        };
        assert_eq!(certified_cut(&examples, &quiet).unwrap(), 0.5);
        let loose = tally(&examples, 0.45, 0.5);
        assert_eq!((loose.released, loose.errors), (5, 5));
    }

    #[test]
    fn a_cut_that_changes_no_verdict_is_not_inferior() {
        let mut train = many(69, 0.9, true, true);
        train.extend(many(31, 0.9, true, false));
        let mut holdout = many(70, 0.9, true, true);
        holdout.extend(many(30, 0.9, true, false));
        let s = Settings {
            gate_tightening: true,
            holdout_noise: 0.0,
            ..Settings::new(0.5)
        };
        let report = gate_threshold(&data(&train, &holdout, &[]), 0.5, 0.6, 0, &s).unwrap();
        assert!(report.passed, "{report:?}");
        let mut worse = many(60, 0.55, true, true);
        worse.extend(many(40, 0.9, true, true));
        let refused = gate_threshold(&data(&worse, &worse, &[]), 0.5, 0.6, 0, &s).unwrap();
        assert!(!refused.passed);
        let gate = |name| refused.gates.iter().find(|g| g.name == name).unwrap();
        assert!(gate("G2_ratchet").passed);
        assert!((gate("G4_non_inferiority").value - 0.6).abs() < 1e-9);
    }

    #[test]
    fn an_uncertifiable_loosening_spends_no_holdout_query() {
        let holdout = many(120, 0.9, true, true);
        let champion = Champion {
            cut: 0.6,
            ..Champion::shipped(0.5)
        };
        let s = Settings::new(0.5);
        let out = run(&data(&holdout, &holdout, &[]), champion, &s).unwrap();
        assert_eq!(out.champion.cut, 0.6);
        let report = out.cut_report.unwrap();
        assert_eq!(report.gates[0].name, "G3_noise_charge");
        assert!(!report.passed);
        assert_eq!(out.queries_used, u32::from(out.platt_report.is_some()));
        let quiet = Settings { noise: 0.0, ..s };
        let gated = run(&data(&holdout, &holdout, &[]), champion, &quiet).unwrap();
        assert_eq!(gated.cut_report.unwrap().gates[0].name, "G2_ratchet");
        assert_eq!(
            gated.queries_used,
            1 + u32::from(gated.platt_report.is_some())
        );
    }

    #[test]
    fn the_query_budget_is_enforced() {
        let holdout = many(120, 0.9, true, true);
        let s = Settings::new(0.5);
        let report = gate_threshold(&data(&holdout, &holdout, &[]), 0.5, 0.6, 20, &s).unwrap();
        assert!(!report.passed);
        assert_eq!(report.gates[0].name, "query_budget_spent");
    }

    #[test]
    fn a_better_calibration_passes_and_a_worse_one_is_refused() {
        let mut train = many(100, 0.9, true, false);
        train.extend(many(100, 0.1, false, true));
        let s = Settings::new(0.5);
        let identity = Platt {
            alpha: 1.0,
            beta: 0.0,
        };
        let inverted = Platt {
            alpha: -1.0,
            beta: 0.0,
        };
        let d = data(&train, &train, &[]);
        assert!(
            gate_calibration(&d, identity, inverted, 0, &s)
                .unwrap()
                .passed
        );
        assert!(
            !gate_calibration(&d, inverted, identity, 0, &s)
                .unwrap()
                .passed
        );
    }

    proptest! {
        #[test]
        fn aci_stays_in_range(errors in proptest::collection::vec(any::<bool>(), 1..300), floor in 0.0f64..0.9) {
            let s = Settings::new(floor);
            let mut cut = floor;
            for e in errors {
                cut = aci_step(cut, e, floor, &s);
                prop_assert!(cut >= floor && cut <= 1.0);
            }
        }

        #[test]
        fn certified_cut_never_exceeds_the_global_cut(
            rows in proptest::collection::vec((0.0f64..=1.0, any::<bool>(), any::<bool>()), 0..80),
            noise in 0.0f64..0.04,
        ) {
            let examples: Vec<Example> = rows.into_iter().map(|(a, b, c)| example(a, b, c)).collect();
            let s = Settings { noise, ..Settings::new(0.5) };
            prop_assert!(certified_cut(&examples, &s).unwrap() <= 0.5);
        }
    }
}
