use crate::StatsError;
use crate::binomial::beta_quantile;
use crate::noise::{ControlBatch, ControlTier, MissBound, miss_bound};
use crate::ppi::{PpiEstimate, ppi_mean};
use crate::special::{normal_quantile, probability};

pub const TOLERANCE: f64 = 1e-9;
pub const MIN_CONTROLS_ANSWERED: u64 = 20;
pub const MIN_WEIGHT: f64 = 0.70;
pub const NATURAL_CONTROLS_FLOOR: u64 = 50;
pub const ACCEPT_THRESHOLD: f64 = 0.95;
pub const KAPPA_FLOOR: f64 = 0.60;
pub const BANDS: usize = 3;
pub const BAND_REFERENCE_CUT: f64 = 0.5;
pub const BAND_EDGES: [f64; 2] = [0.35, 0.15];
const EPS: f64 = 1e-6;
const BAND_RESIDUAL_CLAMP: f64 = 3.0;
const BAND_PRIOR_BOUNDS: (f64, f64) = (0.02, 0.98);

pub fn band_margin(score: f64, cut: f64) -> f64 {
    let side = if score >= cut { 1.0 - cut } else { cut };
    if !(score.is_finite() && cut.is_finite() && side > 0.0) {
        return 1.0;
    }
    BAND_REFERENCE_CUT * (score - cut).abs() / side
}

pub fn band_of_score(score: f64, cut: f64) -> usize {
    let margin = band_margin(score, cut);
    if margin < BAND_EDGES[1] {
        2
    } else if margin < BAND_EDGES[0] {
        1
    } else {
        0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prior {
    pub sensitivity: f64,
    pub specificity: f64,
    pub strength: f64,
}

impl Default for Prior {
    fn default() -> Self {
        Self {
            sensitivity: 0.9,
            specificity: 0.9,
            strength: 10.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitOptions {
    pub prior: Prior,
    pub max_iterations: usize,
    pub convergence: f64,
    pub default_prevalence: f64,
    pub pessimism: f64,
    pub band_strength: f64,
}

impl Default for FitOptions {
    fn default() -> Self {
        Self {
            prior: Prior::default(),
            max_iterations: 500,
            convergence: 1e-9,
            default_prevalence: 0.5,
            pessimism: 0.05,
            band_strength: 20.0,
        }
    }
}

impl FitOptions {
    fn check(&self) -> Result<(), StatsError> {
        probability("prior sensitivity", self.prior.sensitivity)?;
        probability("prior specificity", self.prior.specificity)?;
        probability("default prevalence", self.default_prevalence)?;
        probability("pessimism", self.pessimism)?;
        if !(self.prior.strength.is_finite() && self.prior.strength > 0.0) {
            return Err(StatsError::InvalidArgument {
                name: "prior strength",
                value: self.prior.strength,
            });
        }
        if !(self.band_strength.is_finite() && self.band_strength > 0.0) {
            return Err(StatsError::InvalidArgument {
                name: "band strength",
                value: self.band_strength,
            });
        }
        if !(self.convergence.is_finite() && self.convergence > 0.0) || self.max_iterations == 0 {
            return Err(StatsError::InvalidArgument {
                name: "convergence",
                value: self.convergence,
            });
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ControlTally {
    pub true_positive: u64,
    pub false_negative: u64,
    pub true_negative: u64,
    pub false_positive: u64,
    pub natural: u64,
}

impl ControlTally {
    pub fn positives(&self) -> u64 {
        self.true_positive + self.false_negative
    }

    pub fn negatives(&self) -> u64 {
        self.true_negative + self.false_positive
    }

    pub fn answered(&self) -> u64 {
        self.positives() + self.negatives()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BandCounts {
    pub true_positive: u64,
    pub false_negative: u64,
    pub true_negative: u64,
    pub false_positive: u64,
}

impl BandCounts {
    pub fn positives(&self) -> u64 {
        self.true_positive + self.false_negative
    }

    pub fn negatives(&self) -> u64 {
        self.true_negative + self.false_positive
    }

    pub fn answered(&self) -> u64 {
        self.positives() + self.negatives()
    }

    pub fn add(&mut self, other: &BandCounts) {
        self.true_positive += other.true_positive;
        self.false_negative += other.false_negative;
        self.true_negative += other.true_negative;
        self.false_positive += other.false_positive;
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BandData {
    pub item_bands: Vec<Option<usize>>,
    pub controls: Vec<[BandCounts; BANDS]>,
}

impl BandData {
    fn active(&self) -> bool {
        self.controls.iter().flatten().any(|c| c.answered() > 0)
            && self.item_bands.iter().any(Option::is_some)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandReliability {
    pub sensitivity: f64,
    pub specificity: f64,
    pub sensitivity_lo: f64,
    pub specificity_lo: f64,
    pub weight_sensitivity: f64,
    pub weight_specificity: f64,
    pub controls: u64,
    pub weighted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vote {
    pub item: usize,
    pub labeller: usize,
    pub supported: bool,
    pub blind: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub group: usize,
    pub audit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reliability {
    pub sensitivity: f64,
    pub specificity: f64,
    pub sensitivity_lo: f64,
    pub specificity_lo: f64,
    pub weight_sensitivity: f64,
    pub weight_specificity: f64,
    pub controls: u64,
    pub votes: usize,
    pub weighted: bool,
    pub bands: Option<[BandReliability; BANDS]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Trusted { supported: bool },
    NeedsSecondLabel,
    Adjudicate,
    Pending,
    Excluded,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeightedVote {
    pub sensitivity: f64,
    pub specificity: f64,
    pub supported: bool,
    pub blind: bool,
    pub labeller: usize,
}

fn clamp(p: f64) -> f64 {
    p.clamp(EPS, 1.0 - EPS)
}

fn logit(p: f64) -> f64 {
    let p = clamp(p);
    (p / (1.0 - p)).ln()
}

fn sigmoid(x: f64) -> f64 {
    if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        let e = x.exp();
        e / (1.0 + e)
    }
}

fn contribution(sensitivity: f64, specificity: f64, supported: bool) -> f64 {
    let (a, b) = (clamp(sensitivity), clamp(specificity));
    if supported {
        (a / (1.0 - b)).ln()
    } else {
        ((1.0 - a) / b).ln()
    }
}

pub fn posterior(prevalence: f64, votes: &[(f64, f64, bool)]) -> f64 {
    sigmoid(
        logit(prevalence)
            + votes
                .iter()
                .map(|&(a, b, supported)| contribution(a, b, supported))
                .sum::<f64>(),
    )
}

pub fn decide(
    prevalence: f64,
    votes: &[WeightedVote],
    champion_supported: Option<bool>,
    two_person_rule: bool,
    threshold: f64,
) -> Result<Decision, StatsError> {
    if !(threshold > 0.5 && threshold < 1.0) {
        return Err(StatsError::InvalidProbability {
            name: "threshold",
            value: threshold,
        });
    }
    if votes.is_empty() || !votes.iter().any(|v| v.blind) {
        return Ok(Decision::Pending);
    }
    let tuples: Vec<(f64, f64, bool)> = votes
        .iter()
        .map(|v| (v.sensitivity, v.specificity, v.supported))
        .collect();
    let p = posterior(prevalence, &tuples);
    let supported = if p + TOLERANCE >= threshold {
        true
    } else if p - TOLERANCE <= 1.0 - threshold {
        false
    } else if votes.len() >= 2 {
        return Ok(Decision::Adjudicate);
    } else {
        return Ok(Decision::Pending);
    };
    if supported && champion_supported == Some(false) && two_person_rule {
        let mut blind: Vec<usize> = votes
            .iter()
            .filter(|v| v.blind)
            .map(|v| v.labeller)
            .collect();
        blind.sort_unstable();
        blind.dedup();
        if blind.len() < 2 {
            return Ok(Decision::NeedsSecondLabel);
        }
    }
    Ok(Decision::Trusted { supported })
}

#[derive(Debug, Clone)]
pub struct LabelModel {
    pub reliability: Vec<Reliability>,
    pub prevalence: Vec<f64>,
    pub posterior: Vec<f64>,
    pub pessimistic: Vec<f64>,
    pub iterations: usize,
    pub converged: bool,
    pub single_labeller: bool,
    pub active_labellers: usize,
    pub banded: bool,
    items: Vec<Item>,
    item_bands: Vec<Option<usize>>,
    votes: Vec<Vec<Vote>>,
    tallies: Vec<ControlTally>,
}

struct Accumulator {
    true_positive: f64,
    false_negative: f64,
    true_negative: f64,
    false_positive: f64,
}

impl Accumulator {
    fn of(c: &ControlTally) -> Self {
        Self {
            true_positive: c.true_positive as f64,
            false_negative: c.false_negative as f64,
            true_negative: c.true_negative as f64,
            false_positive: c.false_positive as f64,
        }
    }

    fn of_band(c: &BandCounts) -> Self {
        Self {
            true_positive: c.true_positive as f64,
            false_negative: c.false_negative as f64,
            true_negative: c.true_negative as f64,
            false_positive: c.false_positive as f64,
        }
    }

    fn add(&mut self, supported: bool, p: f64) {
        if supported {
            self.true_positive += p;
            self.false_positive += 1.0 - p;
        } else {
            self.false_negative += p;
            self.true_negative += 1.0 - p;
        }
    }
}

struct BandState {
    prior_sens: Vec<[f64; BANDS]>,
    prior_spec: Vec<[f64; BANDS]>,
    sens: Vec<[f64; BANDS]>,
    spec: Vec<[f64; BANDS]>,
}

fn residual(observed: u64, total: u64, expected: f64) -> f64 {
    let rate = (observed as f64 + 0.5) / (total as f64 + 1.0);
    (logit(rate) - logit(expected)).clamp(-BAND_RESIDUAL_CLAMP, BAND_RESIDUAL_CLAMP)
}

fn band_priors(
    data: &BandData,
    labellers: usize,
    options: &FitOptions,
) -> (Vec<[f64; BANDS]>, Vec<[f64; BANDS]>) {
    let (a_bar, b_bar, strength) = (
        options.prior.sensitivity,
        options.prior.specificity,
        options.band_strength,
    );
    let mut pop_sens = [a_bar; BANDS];
    let mut pop_spec = [b_bar; BANDS];
    for k in 0..BANDS {
        let (mut tp, mut p, mut tn, mut n) = (0_u64, 0_u64, 0_u64, 0_u64);
        for c in data.controls.iter().map(|c| &c[k]) {
            tp += c.true_positive;
            p += c.positives();
            tn += c.true_negative;
            n += c.negatives();
        }
        pop_sens[k] = (strength * a_bar + tp as f64) / (strength + p as f64);
        pop_spec[k] = (strength * b_bar + tn as f64) / (strength + n as f64);
    }
    let bound = |p: f64| p.clamp(BAND_PRIOR_BOUNDS.0, BAND_PRIOR_BOUNDS.1);
    let mut prior_sens = Vec::with_capacity(labellers);
    let mut prior_spec = Vec::with_capacity(labellers);
    for j in 0..labellers {
        let bands = &data.controls[j];
        let (mut s_sum, mut s_n, mut p_sum, mut p_n) = (0.0, 0.0, 0.0, 0.0);
        for k in 0..BANDS {
            let c = &bands[k];
            s_sum += c.positives() as f64 * residual(c.true_positive, c.positives(), pop_sens[k]);
            s_n += c.positives() as f64;
            p_sum += c.negatives() as f64 * residual(c.true_negative, c.negatives(), pop_spec[k]);
            p_n += c.negatives() as f64;
        }
        let skill_sens = s_sum / (s_n + options.prior.strength);
        let skill_spec = p_sum / (p_n + options.prior.strength);
        let mut row_sens = [0.0; BANDS];
        let mut row_spec = [0.0; BANDS];
        for k in 0..BANDS {
            row_sens[k] = bound(sigmoid(logit(pop_sens[k]) + skill_sens));
            row_spec[k] = bound(sigmoid(logit(pop_spec[k]) + skill_spec));
        }
        prior_sens.push(row_sens);
        prior_spec.push(row_spec);
    }
    (prior_sens, prior_spec)
}

fn posterior_mean(prior: f64, strength: f64, hits: f64, misses: f64) -> f64 {
    (strength * prior + hits) / (strength + hits + misses)
}

pub fn fit(
    items: &[Item],
    votes: &[Vote],
    controls: &[ControlTally],
    options: &FitOptions,
) -> Result<LabelModel, StatsError> {
    fit_with_bands(items, votes, controls, None, options)
}

pub fn fit_with_bands(
    items: &[Item],
    votes: &[Vote],
    controls: &[ControlTally],
    band_data: Option<&BandData>,
    options: &FitOptions,
) -> Result<LabelModel, StatsError> {
    options.check()?;
    let labellers = controls.len();
    let groups = items.iter().map(|i| i.group + 1).max().unwrap_or(1);
    if let Some(d) = band_data {
        if d.item_bands.len() != items.len() {
            return Err(StatsError::LengthMismatch {
                labelled: items.len(),
                predictions: d.item_bands.len(),
            });
        }
        if d.controls.len() != labellers {
            return Err(StatsError::LengthMismatch {
                labelled: labellers,
                predictions: d.controls.len(),
            });
        }
        if let Some(&k) = d.item_bands.iter().flatten().find(|&&k| k >= BANDS) {
            return Err(StatsError::InvalidArgument {
                name: "band",
                value: k as f64,
            });
        }
    }
    let band_data = band_data.filter(|d| d.active());
    let item_bands: Vec<Option<usize>> = match band_data {
        Some(d) => d.item_bands.clone(),
        None => vec![None; items.len()],
    };
    let mut by_item: Vec<Vec<Vote>> = vec![Vec::new(); items.len()];
    for v in votes {
        if v.item >= items.len() {
            return Err(StatsError::InvalidArgument {
                name: "item",
                value: v.item as f64,
            });
        }
        if v.labeller >= labellers {
            return Err(StatsError::InvalidArgument {
                name: "labeller",
                value: v.labeller as f64,
            });
        }
        match by_item[v.item]
            .iter_mut()
            .find(|o| o.labeller == v.labeller)
        {
            Some(existing) => *existing = *v,
            None => by_item[v.item].push(*v),
        }
    }
    let mut voted = vec![0_usize; labellers];
    for v in by_item.iter().flatten() {
        voted[v.labeller] += 1;
    }
    let active_labellers = voted.iter().filter(|&&n| n > 0).count();
    let single_labeller = active_labellers <= 1;
    let (kappa, a_bar, b_bar) = (
        options.prior.strength,
        options.prior.sensitivity,
        options.prior.specificity,
    );
    let mut sens: Vec<f64> = controls
        .iter()
        .map(|c| (kappa * a_bar + c.true_positive as f64) / (kappa + c.positives() as f64))
        .collect();
    let mut spec: Vec<f64> = controls
        .iter()
        .map(|c| (kappa * b_bar + c.true_negative as f64) / (kappa + c.negatives() as f64))
        .collect();
    let mut band_state = band_data.map(|d| {
        let (prior_sens, prior_spec) = band_priors(d, labellers, options);
        let initial = |prior: &Vec<[f64; BANDS]>, pick: fn(&BandCounts) -> (u64, u64)| {
            prior
                .iter()
                .zip(&d.controls)
                .map(|(row, counts)| {
                    let mut out = [0.0; BANDS];
                    for k in 0..BANDS {
                        let (hit, total) = pick(&counts[k]);
                        out[k] = posterior_mean(row[k], kappa, hit as f64, (total - hit) as f64);
                    }
                    out
                })
                .collect::<Vec<_>>()
        };
        let sens = initial(&prior_sens, |c| (c.true_positive, c.positives()));
        let spec = initial(&prior_spec, |c| (c.true_negative, c.negatives()));
        BandState {
            prior_sens,
            prior_spec,
            sens,
            spec,
        }
    });
    let mut pi = vec![options.default_prevalence; groups];
    let mut post = vec![0.5; items.len()];
    let mut iterations = 0;
    let mut converged = false;
    while iterations < options.max_iterations {
        iterations += 1;
        e_step(
            items,
            &by_item,
            &item_bands,
            &pi,
            &sens,
            &spec,
            band_state.as_ref(),
            &mut post,
        );
        let mut change = 0.0_f64;
        if !single_labeller {
            let mut acc: Vec<Accumulator> = controls.iter().map(Accumulator::of).collect();
            let mut band_acc: Vec<[Accumulator; BANDS]> = match band_data {
                Some(d) => d
                    .controls
                    .iter()
                    .map(|row| std::array::from_fn(|k| Accumulator::of_band(&row[k])))
                    .collect(),
                None => Vec::new(),
            };
            for (i, item_votes) in by_item.iter().enumerate() {
                for v in item_votes {
                    acc[v.labeller].add(v.supported, post[i]);
                    if let Some(k) = item_bands[i] {
                        band_acc[v.labeller][k].add(v.supported, post[i]);
                    }
                }
            }
            for (j, a) in acc.iter().enumerate() {
                let s = posterior_mean(a_bar, kappa, a.true_positive, a.false_negative);
                let p = posterior_mean(b_bar, kappa, a.true_negative, a.false_positive);
                change = change.max((s - sens[j]).abs()).max((p - spec[j]).abs());
                sens[j] = s;
                spec[j] = p;
            }
            if let Some(state) = band_state.as_mut() {
                for (j, row) in band_acc.iter().enumerate() {
                    for (k, a) in row.iter().enumerate() {
                        let s = posterior_mean(
                            state.prior_sens[j][k],
                            kappa,
                            a.true_positive,
                            a.false_negative,
                        );
                        let p = posterior_mean(
                            state.prior_spec[j][k],
                            kappa,
                            a.true_negative,
                            a.false_positive,
                        );
                        change = change
                            .max((s - state.sens[j][k]).abs())
                            .max((p - state.spec[j][k]).abs());
                        state.sens[j][k] = s;
                        state.spec[j][k] = p;
                    }
                }
            }
        }
        let mut sum = vec![0.0; groups];
        let mut count = vec![0_usize; groups];
        for (i, item) in items.iter().enumerate() {
            if item.audit && !by_item[i].is_empty() {
                sum[item.group] += post[i];
                count[item.group] += 1;
            }
        }
        for ((current, total), n) in pi.iter_mut().zip(&sum).zip(&count) {
            if *n > 0 {
                let next = (total / *n as f64).clamp(0.01, 0.99);
                change = change.max((next - *current).abs());
                *current = next;
            }
        }
        if change < options.convergence {
            converged = true;
            break;
        }
    }
    e_step(
        items,
        &by_item,
        &item_bands,
        &pi,
        &sens,
        &spec,
        band_state.as_ref(),
        &mut post,
    );
    let reliability = reliabilities(
        &sens,
        &spec,
        controls,
        &voted,
        band_data.zip(band_state.as_ref()),
        options,
    )?;
    let pessimistic = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let tuples: Vec<(f64, f64, bool)> = by_item[i]
                .iter()
                .filter_map(|v| {
                    vote_weights(&reliability[v.labeller], item_bands[i])
                        .map(|(a, b)| (a, b, v.supported))
                })
                .collect();
            posterior(pi[item.group], &tuples)
        })
        .collect();
    Ok(LabelModel {
        reliability,
        prevalence: pi,
        posterior: post,
        pessimistic,
        iterations,
        converged,
        single_labeller,
        active_labellers,
        banded: band_state.is_some(),
        items: items.to_vec(),
        item_bands,
        votes: by_item,
        tallies: controls.to_vec(),
    })
}

fn vote_weights(r: &Reliability, band: Option<usize>) -> Option<(f64, f64)> {
    if !r.weighted {
        return None;
    }
    match (band, &r.bands) {
        (Some(k), Some(bands)) => {
            let b = &bands[k];
            b.weighted
                .then_some((b.weight_sensitivity, b.weight_specificity))
        }
        _ => Some((r.weight_sensitivity, r.weight_specificity)),
    }
}

fn vote_rates(
    sens: &[f64],
    spec: &[f64],
    bands: Option<&BandState>,
    band: Option<usize>,
    labeller: usize,
) -> (f64, f64) {
    match (band, bands) {
        (Some(k), Some(state)) => (state.sens[labeller][k], state.spec[labeller][k]),
        _ => (sens[labeller], spec[labeller]),
    }
}

#[allow(clippy::too_many_arguments)]
fn e_step(
    items: &[Item],
    by_item: &[Vec<Vote>],
    item_bands: &[Option<usize>],
    pi: &[f64],
    sens: &[f64],
    spec: &[f64],
    bands: Option<&BandState>,
    post: &mut [f64],
) {
    for (i, item) in items.iter().enumerate() {
        let tuples: Vec<(f64, f64, bool)> = by_item[i]
            .iter()
            .map(|v| {
                let (a, b) = vote_rates(sens, spec, bands, item_bands[i], v.labeller);
                (a, b, v.supported)
            })
            .collect();
        post[i] = posterior(pi[item.group], &tuples);
    }
}

fn reliabilities(
    sens: &[f64],
    spec: &[f64],
    controls: &[ControlTally],
    voted: &[usize],
    banded: Option<(&BandData, &BandState)>,
    options: &FitOptions,
) -> Result<Vec<Reliability>, StatsError> {
    let (kappa, a_bar, b_bar) = (
        options.prior.strength,
        options.prior.sensitivity,
        options.prior.specificity,
    );
    controls
        .iter()
        .enumerate()
        .map(|(j, c)| {
            let sens_lo = beta_quantile(
                kappa * a_bar + c.true_positive as f64,
                kappa * (1.0 - a_bar) + c.false_negative as f64,
                options.pessimism,
            )?;
            let spec_lo = beta_quantile(
                kappa * b_bar + c.true_negative as f64,
                kappa * (1.0 - b_bar) + c.false_positive as f64,
                options.pessimism,
            )?;
            let capped = c.natural < NATURAL_CONTROLS_FLOOR;
            let (weight_sens, weight_spec) = if capped {
                (sens_lo.min(a_bar), spec_lo.min(b_bar))
            } else {
                (sens_lo, spec_lo)
            };
            let weighted = c.answered() >= MIN_CONTROLS_ANSWERED
                && weight_sens >= MIN_WEIGHT
                && weight_spec >= MIN_WEIGHT;
            let bands = banded
                .map(
                    |(data, state)| -> Result<[BandReliability; BANDS], StatsError> {
                        let mut out = [None; BANDS];
                        for (k, slot) in out.iter_mut().enumerate() {
                            let counts = &data.controls[j][k];
                            let (pa, pb) = (state.prior_sens[j][k], state.prior_spec[j][k]);
                            let lo_s = beta_quantile(
                                kappa * pa + counts.true_positive as f64,
                                kappa * (1.0 - pa) + counts.false_negative as f64,
                                options.pessimism,
                            )?;
                            let lo_p = beta_quantile(
                                kappa * pb + counts.true_negative as f64,
                                kappa * (1.0 - pb) + counts.false_positive as f64,
                                options.pessimism,
                            )?;
                            let (ws, wp) = if capped {
                                (lo_s.min(a_bar), lo_p.min(b_bar))
                            } else {
                                (lo_s, lo_p)
                            };
                            *slot = Some(BandReliability {
                                sensitivity: state.sens[j][k],
                                specificity: state.spec[j][k],
                                sensitivity_lo: lo_s,
                                specificity_lo: lo_p,
                                weight_sensitivity: ws,
                                weight_specificity: wp,
                                controls: counts.answered(),
                                weighted: ws >= MIN_WEIGHT && wp >= MIN_WEIGHT,
                            });
                        }
                        Ok(out.map(|b| b.unwrap_or(EMPTY_BAND)))
                    },
                )
                .transpose()?;
            Ok(Reliability {
                sensitivity: sens[j],
                specificity: spec[j],
                sensitivity_lo: sens_lo,
                specificity_lo: spec_lo,
                weight_sensitivity: weight_sens,
                weight_specificity: weight_spec,
                controls: c.answered(),
                votes: voted[j],
                weighted,
                bands,
            })
        })
        .collect()
}

const EMPTY_BAND: BandReliability = BandReliability {
    sensitivity: 0.0,
    specificity: 0.0,
    sensitivity_lo: 0.0,
    specificity_lo: 0.0,
    weight_sensitivity: 0.0,
    weight_specificity: 0.0,
    controls: 0,
    weighted: false,
};

impl LabelModel {
    pub fn items(&self) -> usize {
        self.items.len()
    }

    pub fn votes_for(&self, item: usize) -> &[Vote] {
        &self.votes[item]
    }

    pub fn decide(
        &self,
        item: usize,
        champion_supported: Option<bool>,
        excluded: bool,
        threshold: f64,
    ) -> Result<Decision, StatsError> {
        if excluded {
            return Ok(Decision::Excluded);
        }
        let weighted: Vec<WeightedVote> = self.votes[item]
            .iter()
            .filter_map(|v| {
                vote_weights(&self.reliability[v.labeller], self.item_bands[item]).map(|(a, b)| {
                    WeightedVote {
                        sensitivity: a,
                        specificity: b,
                        supported: v.supported,
                        blind: v.blind,
                        labeller: v.labeller,
                    }
                })
            })
            .collect();
        decide(
            self.prevalence[self.items[item].group],
            &weighted,
            champion_supported,
            self.active_labellers >= 2,
            threshold,
        )
    }

    pub fn agreement(&self) -> Agreement {
        let all: Vec<Vote> = self.votes.iter().flatten().copied().collect();
        agreement(&self.items, &all)
    }

    pub fn miss_bound(
        &self,
        delta: f64,
        reference: Option<NoiseReference>,
    ) -> Result<MissBound, StatsError> {
        let mut controls = 0;
        let mut missed = 0;
        let mut sentences = 0;
        for (j, r) in self.reliability.iter().enumerate() {
            if r.weighted {
                let t = &self.tallies[j];
                controls += t.negatives();
                missed += t.false_positive;
                sentences += t.answered() + r.votes as u64;
            }
        }
        let local = ControlTier {
            name: "local controls".into(),
            batches: vec![ControlBatch {
                controls,
                missed,
                sentences,
            }],
        };
        let second = match reference {
            Some(r) => ControlTier {
                name: "population reference".into(),
                batches: vec![ControlBatch {
                    controls: r.negatives,
                    missed: r.missed,
                    sentences: r.sentences,
                }],
            },
            None => ControlTier {
                name: "local controls (no reference)".into(),
                batches: local.batches.clone(),
            },
        };
        miss_bound(&[local, second], delta)
    }

    pub fn rereview(&self, threshold: f64) -> Result<Vec<usize>, StatsError> {
        probability("threshold", threshold)?;
        let mut flagged = Vec::new();
        for (i, item) in self.items.iter().enumerate() {
            let votes = &self.votes[i];
            if votes.len() < 2 {
                continue;
            }
            let disagrees = votes.iter().any(|v| {
                let others: Vec<(f64, f64, bool)> = votes
                    .iter()
                    .filter(|o| o.labeller != v.labeller)
                    .map(|o| {
                        let r = &self.reliability[o.labeller];
                        let (a, b) = match (self.item_bands[i], &r.bands) {
                            (Some(k), Some(bands)) => (bands[k].sensitivity, bands[k].specificity),
                            _ => (r.sensitivity, r.specificity),
                        };
                        (a, b, o.supported)
                    })
                    .collect();
                let p = posterior(self.prevalence[item.group], &others);
                let class = if v.supported { p } else { 1.0 - p };
                class < threshold
            });
            if disagrees {
                flagged.push(i);
            }
        }
        Ok(flagged)
    }
}

pub fn rereview_external(
    labels: &[(usize, bool)],
    p_supported: &[f64],
    threshold: f64,
) -> Result<Vec<usize>, StatsError> {
    probability("threshold", threshold)?;
    let mut flagged = Vec::new();
    for &(item, supported) in labels {
        let Some(&p) = p_supported.get(item) else {
            return Err(StatsError::InvalidArgument {
                name: "item",
                value: item as f64,
            });
        };
        if p.is_nan() || !(0.0..=1.0).contains(&p) {
            return Err(StatsError::InvalidScore(p));
        }
        let class = if supported { p } else { 1.0 - p };
        if class < threshold && !flagged.contains(&item) {
            flagged.push(item);
        }
    }
    flagged.sort_unstable();
    Ok(flagged)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoiseReference {
    pub negatives: u64,
    pub missed: u64,
    pub sentences: u64,
}

pub fn risk_bound(observed_upper: f64, miss_upper: f64) -> Result<f64, StatsError> {
    for (name, value) in [
        ("observed risk", observed_upper),
        ("miss bound", miss_upper),
    ] {
        if value.is_nan() || !(0.0..=1.0).contains(&value) {
            return Err(StatsError::InvalidArgument { name, value });
        }
    }
    Ok((observed_upper + miss_upper).min(1.0))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Agreement {
    pub doubly_labelled: usize,
    pub labellers: usize,
    pub kappa: Option<f64>,
    pub alpha: Option<f64>,
}

impl Agreement {
    pub fn value(&self) -> Option<f64> {
        if self.labellers > 2 {
            self.alpha
        } else {
            self.kappa
        }
    }

    pub fn permits_adapter_training(&self) -> bool {
        self.value().is_some_and(|v| v >= KAPPA_FLOOR)
    }
}

pub fn cohens_kappa(pairs: &[(bool, bool)]) -> Option<f64> {
    if pairs.is_empty() {
        return None;
    }
    let n = pairs.len() as f64;
    let agree = pairs.iter().filter(|(a, b)| a == b).count() as f64 / n;
    let first = pairs.iter().filter(|(a, _)| *a).count() as f64 / n;
    let second = pairs.iter().filter(|(_, b)| *b).count() as f64 / n;
    let chance = first * second + (1.0 - first) * (1.0 - second);
    if (1.0 - chance).abs() < TOLERANCE {
        None
    } else {
        Some((agree - chance) / (1.0 - chance))
    }
}

pub fn krippendorff_alpha(units: &[Vec<bool>]) -> Option<f64> {
    let (mut pairs, mut ones, mut zeros) = (0.0_f64, 0.0_f64, 0.0_f64);
    for unit in units.iter().filter(|u| u.len() >= 2) {
        let m = unit.len() as f64;
        let n1 = unit.iter().filter(|&&v| v).count() as f64;
        let n0 = m - n1;
        pairs += n1 * n0 / (m - 1.0);
        ones += n1;
        zeros += n0;
    }
    let n = ones + zeros;
    if n < 2.0 {
        return None;
    }
    let observed = 2.0 * pairs / n;
    let expected = 2.0 * ones * zeros / (n * (n - 1.0));
    if expected < TOLERANCE {
        None
    } else {
        Some(1.0 - observed / expected)
    }
}

pub fn agreement(items: &[Item], votes: &[Vote]) -> Agreement {
    let mut by_item: Vec<Vec<&Vote>> = vec![Vec::new(); items.len()];
    for v in votes {
        if v.blind && v.item < items.len() && items[v.item].audit {
            by_item[v.item].push(v);
        }
    }
    let doubly: Vec<&Vec<&Vote>> = by_item.iter().filter(|v| v.len() >= 2).collect();
    let mut labellers: Vec<usize> = doubly
        .iter()
        .flat_map(|v| v.iter().map(|x| x.labeller))
        .collect();
    labellers.sort_unstable();
    labellers.dedup();
    let units: Vec<Vec<bool>> = doubly
        .iter()
        .map(|v| v.iter().map(|x| x.supported).collect())
        .collect();
    let mut weighted_kappa = 0.0;
    let mut weight = 0.0;
    for (x, &a) in labellers.iter().enumerate() {
        for &b in &labellers[x + 1..] {
            let shared: Vec<(bool, bool)> = doubly
                .iter()
                .filter_map(|v| {
                    let first = v.iter().find(|o| o.labeller == a)?;
                    let second = v.iter().find(|o| o.labeller == b)?;
                    Some((first.supported, second.supported))
                })
                .collect();
            if let Some(k) = cohens_kappa(&shared) {
                weighted_kappa += k * shared.len() as f64;
                weight += shared.len() as f64;
            }
        }
    }
    Agreement {
        doubly_labelled: doubly.len(),
        labellers: labellers.len(),
        kappa: (weight > 0.0).then(|| weighted_kappa / weight),
        alpha: krippendorff_alpha(&units),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unit {
    pub inclusion: f64,
    pub drawn: bool,
    pub label: Option<f64>,
    pub prediction: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub estimate: f64,
    pub std_error: f64,
    pub lower: f64,
    pub upper: f64,
    pub population: usize,
    pub drawn: usize,
    pub labelled: usize,
}

pub fn total_inclusion(audit_p: f64, active_p: f64) -> f64 {
    1.0 - (1.0 - audit_p.clamp(0.0, 1.0)) * (1.0 - active_p.clamp(0.0, 1.0))
}

fn validate(units: &[Unit], level: f64) -> Result<(), StatsError> {
    probability("level", level)?;
    if units.is_empty() {
        return Err(StatsError::EmptySample);
    }
    for u in units {
        if u.inclusion.is_nan() || u.inclusion <= 0.0 || u.inclusion > 1.0 {
            return Err(StatsError::InvalidProbability {
                name: "inclusion",
                value: u.inclusion,
            });
        }
        if let Some(y) = u.label
            && (y.is_nan() || !(0.0..=1.0).contains(&y))
        {
            return Err(StatsError::InvalidObservation(y));
        }
        if u.prediction.is_nan() || !(0.0..=1.0).contains(&u.prediction) {
            return Err(StatsError::InvalidScore(u.prediction));
        }
    }
    Ok(())
}

fn finish(
    units: &[Unit],
    estimate: f64,
    variance: f64,
    level: f64,
) -> Result<Estimate, StatsError> {
    let std_error = variance.max(0.0).sqrt();
    let half = normal_quantile((1.0 + level) / 2.0)? * std_error;
    Ok(Estimate {
        estimate,
        std_error,
        lower: estimate - half,
        upper: estimate + half,
        population: units.len(),
        drawn: units.iter().filter(|u| u.drawn).count(),
        labelled: units
            .iter()
            .filter(|u| u.drawn && u.label.is_some())
            .count(),
    })
}

pub fn horvitz_thompson(units: &[Unit], level: f64) -> Result<Estimate, StatsError> {
    validate(units, level)?;
    let n = units.len() as f64;
    let (mut total, mut variance) = (0.0, 0.0);
    for u in units {
        if let (true, Some(y)) = (u.drawn, u.label) {
            total += y / u.inclusion;
            variance += (1.0 - u.inclusion) / (u.inclusion * u.inclusion) * y * y;
        }
    }
    finish(units, total / n, variance / (n * n), level)
}

pub fn active_inference(units: &[Unit], level: f64) -> Result<Estimate, StatsError> {
    validate(units, level)?;
    let n = units.len() as f64;
    let (mut total, mut variance) = (0.0, 0.0);
    for u in units {
        total += u.prediction;
        if let (true, Some(y)) = (u.drawn, u.label) {
            let residual = y - u.prediction;
            total += residual / u.inclusion;
            variance += (1.0 - u.inclusion) / (u.inclusion * u.inclusion) * residual * residual;
        }
    }
    finish(units, total / n, variance / (n * n), level)
}

pub fn audit_ppi(
    labels: &[f64],
    predictions_labelled: &[f64],
    predictions_all: &[f64],
    level: f64,
) -> Result<PpiEstimate, StatsError> {
    ppi_mean(labels, predictions_labelled, predictions_all, level)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub fit: FitOptions,
    pub threshold: f64,
    pub rereview: f64,
    pub miss_delta: f64,
    pub reference: Option<NoiseReference>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            fit: FitOptions::default(),
            threshold: ACCEPT_THRESHOLD,
            rereview: 0.2,
            miss_delta: 0.05,
            reference: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ItemContext {
    pub champion_supported: Option<bool>,
    pub excluded: bool,
}

#[derive(Debug, Clone)]
pub struct Analysis {
    pub model: LabelModel,
    pub decisions: Vec<Decision>,
    pub agreement: Agreement,
    pub miss_bound: Result<MissBound, StatsError>,
    pub rereview: Vec<usize>,
}

pub fn analyse(
    items: &[Item],
    context: &[ItemContext],
    votes: &[Vote],
    controls: &[ControlTally],
    settings: &Settings,
) -> Result<Analysis, StatsError> {
    analyse_with_bands(items, context, votes, controls, None, settings)
}

pub fn analyse_with_bands(
    items: &[Item],
    context: &[ItemContext],
    votes: &[Vote],
    controls: &[ControlTally],
    bands: Option<&BandData>,
    settings: &Settings,
) -> Result<Analysis, StatsError> {
    if context.len() != items.len() {
        return Err(StatsError::LengthMismatch {
            labelled: items.len(),
            predictions: context.len(),
        });
    }
    let model = fit_with_bands(items, votes, controls, bands, &settings.fit)?;
    let decisions = context
        .iter()
        .enumerate()
        .map(|(i, c)| model.decide(i, c.champion_supported, c.excluded, settings.threshold))
        .collect::<Result<Vec<_>, _>>()?;
    let agreement = model.agreement();
    let miss_bound = model.miss_bound(settings.miss_delta, settings.reference);
    let rereview = model.rereview(settings.rereview)?;
    Ok(Analysis {
        model,
        decisions,
        agreement,
        miss_bound,
        rereview,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn weighted(a: f64, b: f64, supported: bool, labeller: usize) -> WeightedVote {
        WeightedVote {
            sensitivity: a,
            specificity: b,
            supported,
            blind: true,
            labeller,
        }
    }

    #[test]
    fn worked_example_one_labeller_at_095_is_accepted_at_the_threshold() {
        let p = posterior(0.5, &[(0.95, 0.95, true)]);
        assert!((p - 0.95).abs() < 1e-12);
        let d = decide(0.5, &[weighted(0.95, 0.95, true, 0)], None, false, 0.95).unwrap();
        assert_eq!(d, Decision::Trusted { supported: true });
    }

    #[test]
    fn worked_example_one_labeller_at_090_is_not_accepted_two_agreeing_are() {
        let one = decide(0.5, &[weighted(0.9, 0.9, true, 0)], None, false, 0.95).unwrap();
        assert_eq!(one, Decision::Pending);
        let two = decide(
            0.5,
            &[weighted(0.9, 0.9, true, 0), weighted(0.9, 0.9, true, 1)],
            None,
            false,
            0.95,
        )
        .unwrap();
        assert_eq!(two, Decision::Trusted { supported: true });
        let p = posterior(0.5, &[(0.9, 0.9, true), (0.9, 0.9, true)]);
        assert!((p - 81.0 / 82.0).abs() < 1e-12);
        assert!((p - 0.988).abs() < 5e-4);
    }

    #[test]
    fn negative_label_tightens_with_one_blind_label() {
        let d = decide(
            0.5,
            &[weighted(0.96, 0.96, false, 0)],
            Some(true),
            true,
            0.95,
        )
        .unwrap();
        assert_eq!(d, Decision::Trusted { supported: false });
    }

    #[test]
    fn loosening_label_needs_two_independent_blind_labels_when_two_are_active() {
        let one = [weighted(0.97, 0.97, true, 0)];
        assert_eq!(
            decide(0.5, &one, Some(false), true, 0.95).unwrap(),
            Decision::NeedsSecondLabel
        );
        assert_eq!(
            decide(0.5, &one, Some(false), false, 0.95).unwrap(),
            Decision::Trusted { supported: true }
        );
        assert_eq!(
            decide(0.5, &one, Some(true), true, 0.95).unwrap(),
            Decision::Trusted { supported: true }
        );
        let same_twice = [weighted(0.97, 0.97, true, 0), weighted(0.97, 0.97, true, 0)];
        assert_eq!(
            decide(0.5, &same_twice, Some(false), true, 0.95).unwrap(),
            Decision::NeedsSecondLabel
        );
        let two = [weighted(0.97, 0.97, true, 0), weighted(0.97, 0.97, true, 1)];
        assert_eq!(
            decide(0.5, &two, Some(false), true, 0.95).unwrap(),
            Decision::Trusted { supported: true }
        );
    }

    #[test]
    fn disagreement_after_two_labels_goes_to_adjudication() {
        let votes = [weighted(0.9, 0.9, true, 0), weighted(0.9, 0.9, false, 1)];
        assert_eq!(
            decide(0.5, &votes, None, true, 0.95).unwrap(),
            Decision::Adjudicate
        );
    }

    #[test]
    fn a_claim_without_a_blind_label_is_never_trusted() {
        let mut v = weighted(0.99, 0.99, true, 0);
        v.blind = false;
        assert_eq!(
            decide(0.5, &[v, v], None, false, 0.95).unwrap(),
            Decision::Pending
        );
    }

    fn tally(a: f64, b: f64, n: u64, rng: &mut fastrand::Rng) -> ControlTally {
        let mut t = ControlTally::default();
        for _ in 0..n {
            if rng.f64() < a {
                t.true_positive += 1;
            } else {
                t.false_negative += 1;
            }
            if rng.f64() < b {
                t.true_negative += 1;
            } else {
                t.false_positive += 1;
            }
        }
        t
    }

    fn simulate(
        seed: u64,
        truth: &[(f64, f64)],
        prevalence: f64,
        n: usize,
        per_item: usize,
        control_pairs: u64,
    ) -> (Vec<Item>, Vec<Vote>, Vec<ControlTally>, Vec<bool>) {
        let mut rng = fastrand::Rng::with_seed(seed);
        let items: Vec<Item> = (0..n)
            .map(|_| Item {
                group: 0,
                audit: rng.f64() < 0.5,
            })
            .collect();
        let y: Vec<bool> = (0..n).map(|_| rng.f64() < prevalence).collect();
        let mut votes = Vec::new();
        for (i, &yi) in y.iter().enumerate() {
            let mut ids: Vec<usize> = (0..truth.len()).collect();
            rng.shuffle(&mut ids);
            for &j in ids.iter().take(per_item) {
                let (a, b) = truth[j];
                let said = if yi { rng.f64() < a } else { rng.f64() >= b };
                votes.push(Vote {
                    item: i,
                    labeller: j,
                    supported: said,
                    blind: true,
                });
            }
        }
        let tallies = truth
            .iter()
            .map(|&(a, b)| tally(a, b, control_pairs, &mut rng))
            .collect();
        (items, votes, tallies, y)
    }

    #[test]
    fn recovers_simulated_reliabilities_and_prevalence() {
        let truth = [(0.95, 0.9), (0.85, 0.95), (0.9, 0.8), (0.97, 0.92)];
        let (items, votes, tallies, _) = simulate(7, &truth, 0.6, 3000, 3, 40);
        let model = fit(&items, &votes, &tallies, &FitOptions::default()).unwrap();
        assert!(model.converged);
        for (r, &(a, b)) in model.reliability.iter().zip(&truth) {
            assert!((r.sensitivity - a).abs() < 0.05, "{} vs {a}", r.sensitivity);
            assert!((r.specificity - b).abs() < 0.05, "{} vs {b}", r.specificity);
        }
        assert!((model.prevalence[0] - 0.6).abs() < 0.05);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(12))]

        #[test]
        fn recovered_reliabilities_stay_within_tolerance(
            seed in 0_u64..10_000,
            a in prop::collection::vec(0.8_f64..0.98, 3..5),
            b in prop::collection::vec(0.8_f64..0.98, 3..5),
            prevalence in 0.3_f64..0.7,
        ) {
            let l = a.len().min(b.len());
            let truth: Vec<(f64, f64)> = (0..l).map(|j| (a[j], b[j])).collect();
            let (items, votes, tallies, _) = simulate(seed, &truth, prevalence, 2500, 3.min(l), 40);
            let model = fit(&items, &votes, &tallies, &FitOptions::default()).unwrap();
            for (r, &(ta, tb)) in model.reliability.iter().zip(&truth) {
                prop_assert!((r.sensitivity - ta).abs() < 0.07);
                prop_assert!((r.specificity - tb).abs() < 0.07);
            }
            prop_assert!(model.posterior.iter().all(|p| (0.0..=1.0).contains(p)));
        }
    }

    #[test]
    fn controls_prevent_label_switching() {
        let truth = [(0.9, 0.9), (0.9, 0.9)];
        let (items, votes, tallies, _) = simulate(3, &truth, 0.5, 1500, 2, 30);
        let model = fit(&items, &votes, &tallies, &FitOptions::default()).unwrap();
        assert!(
            model
                .reliability
                .iter()
                .all(|r| r.sensitivity > 0.5 && r.specificity > 0.5)
        );
    }

    #[test]
    fn single_labeller_uses_controls_only() {
        let mut rng = fastrand::Rng::with_seed(11);
        let control = tally(0.92, 0.88, 200, &mut rng);
        let items: Vec<Item> = (0..400)
            .map(|i| Item {
                group: 0,
                audit: i % 2 == 0,
            })
            .collect();
        let votes: Vec<Vote> = (0..400)
            .map(|i| Vote {
                item: i,
                labeller: 0,
                supported: i % 3 != 0,
                blind: true,
            })
            .collect();
        let options = FitOptions::default();
        let model = fit(&items, &votes, &[control], &options).unwrap();
        assert!(model.single_labeller);
        let k = options.prior.strength;
        let expected_a =
            (k * 0.9 + control.true_positive as f64) / (k + control.positives() as f64);
        let expected_b =
            (k * 0.9 + control.true_negative as f64) / (k + control.negatives() as f64);
        assert!((model.reliability[0].sensitivity - expected_a).abs() < 1e-12);
        assert!((model.reliability[0].specificity - expected_b).abs() < 1e-12);
        let flipped: Vec<Vote> = votes
            .iter()
            .map(|v| Vote {
                supported: !v.supported,
                ..*v
            })
            .collect();
        let other = fit(&items, &flipped, &[control], &options).unwrap();
        assert!((other.reliability[0].sensitivity - expected_a).abs() < 1e-12);
    }

    #[test]
    fn pessimistic_weights_ignore_new_and_weak_labellers() {
        let strong = ControlTally {
            true_positive: 200,
            false_negative: 5,
            true_negative: 200,
            false_positive: 5,
            natural: 60,
        };
        let new = ControlTally {
            true_positive: 5,
            true_negative: 5,
            ..ControlTally::default()
        };
        let weak = ControlTally {
            true_positive: 20,
            false_negative: 20,
            true_negative: 20,
            false_positive: 20,
            natural: 60,
        };
        let items = [Item {
            group: 0,
            audit: true,
        }];
        let votes = [
            Vote {
                item: 0,
                labeller: 0,
                supported: true,
                blind: true,
            },
            Vote {
                item: 0,
                labeller: 1,
                supported: true,
                blind: true,
            },
            Vote {
                item: 0,
                labeller: 2,
                supported: true,
                blind: true,
            },
        ];
        let model = fit(&items, &votes, &[strong, new, weak], &FitOptions::default()).unwrap();
        assert!(model.reliability[0].weighted);
        assert!(!model.reliability[1].weighted);
        assert!(!model.reliability[2].weighted);
        assert!(model.reliability[0].sensitivity_lo < model.reliability[0].sensitivity);
    }

    #[test]
    fn synthetic_controls_are_capped_by_the_population_until_natural_controls_exist() {
        let perfect = ControlTally {
            true_positive: 400,
            true_negative: 400,
            ..ControlTally::default()
        };
        let items = [Item {
            group: 0,
            audit: true,
        }];
        let model = fit(&items, &[], &[perfect], &FitOptions::default()).unwrap();
        let r = &model.reliability[0];
        assert!(r.sensitivity_lo > 0.9);
        assert!((r.weight_sensitivity - 0.9).abs() < 1e-12);
        let natural = ControlTally {
            natural: 50,
            ..perfect
        };
        let model = fit(&items, &[], &[natural], &FitOptions::default()).unwrap();
        assert!(model.reliability[0].weight_sensitivity > 0.9);
    }

    #[test]
    fn model_acceptance_end_to_end_with_asymmetric_rule() {
        let good = ControlTally {
            true_positive: 400,
            true_negative: 400,
            natural: 60,
            ..ControlTally::default()
        };
        let items = [
            Item {
                group: 0,
                audit: true,
            },
            Item {
                group: 0,
                audit: true,
            },
            Item {
                group: 0,
                audit: true,
            },
        ];
        let votes = [
            Vote {
                item: 0,
                labeller: 0,
                supported: true,
                blind: true,
            },
            Vote {
                item: 1,
                labeller: 0,
                supported: true,
                blind: true,
            },
            Vote {
                item: 1,
                labeller: 1,
                supported: true,
                blind: true,
            },
            Vote {
                item: 2,
                labeller: 1,
                supported: false,
                blind: true,
            },
        ];
        let model = fit(&items, &votes, &[good, good], &FitOptions::default()).unwrap();
        assert_eq!(model.active_labellers, 2);
        assert_eq!(
            model.decide(0, Some(false), false, 0.95).unwrap(),
            Decision::NeedsSecondLabel
        );
        assert_eq!(
            model.decide(1, Some(false), false, 0.95).unwrap(),
            Decision::Trusted { supported: true }
        );
        assert_eq!(
            model.decide(2, Some(true), false, 0.95).unwrap(),
            Decision::Trusted { supported: false }
        );
        assert_eq!(
            model.decide(2, Some(true), true, 0.95).unwrap(),
            Decision::Excluded
        );
    }

    #[test]
    fn kappa_and_alpha_match_hand_values() {
        let pairs = [(true, true), (true, true), (false, false), (true, false)];
        let k = cohens_kappa(&pairs).unwrap();
        assert!((k - 0.5).abs() < 1e-12);
        assert_eq!(cohens_kappa(&[(true, true), (true, true)]), None);
        let perfect = vec![vec![true, true], vec![false, false], vec![true, true]];
        assert!((krippendorff_alpha(&perfect).unwrap() - 1.0).abs() < 1e-12);
        let units = vec![
            vec![true, true],
            vec![false, false],
            vec![true, false],
            vec![false, false],
        ];
        let alpha = krippendorff_alpha(&units).unwrap();
        assert!((alpha - 0.5333333333333333).abs() < 1e-9, "{alpha}");
    }

    #[test]
    fn agreement_uses_only_blind_audit_items() {
        let items = [
            Item {
                group: 0,
                audit: true,
            },
            Item {
                group: 0,
                audit: true,
            },
            Item {
                group: 0,
                audit: false,
            },
        ];
        let mk = |item, labeller, supported, blind| Vote {
            item,
            labeller,
            supported,
            blind,
        };
        let votes = [
            mk(0, 0, true, true),
            mk(0, 1, true, true),
            mk(1, 0, false, true),
            mk(1, 1, false, true),
            mk(2, 0, true, true),
            mk(2, 1, false, true),
        ];
        let a = agreement(&items, &votes);
        assert_eq!(a.doubly_labelled, 2);
        assert_eq!(a.labellers, 2);
        assert!((a.kappa.unwrap() - 1.0).abs() < 1e-12);
        assert!(a.permits_adapter_training());
        let none = agreement(&items, &[mk(0, 0, true, true)]);
        assert_eq!(none.value(), None);
        assert!(!none.permits_adapter_training());
    }

    #[test]
    fn noise_bound_adds_the_miss_bound_and_is_capped() {
        let strong = ControlTally {
            true_positive: 200,
            false_negative: 4,
            true_negative: 196,
            false_positive: 4,
            natural: 60,
        };
        let items: Vec<Item> = (0..2000)
            .map(|_| Item {
                group: 0,
                audit: true,
            })
            .collect();
        let votes: Vec<Vote> = (0..2000)
            .map(|item| Vote {
                item,
                labeller: 0,
                supported: true,
                blind: true,
            })
            .collect();
        let model = fit(&items, &votes, &[strong], &FitOptions::default()).unwrap();
        let m = model.miss_bound(0.05, None).unwrap();
        assert!(m.upper > 0.02 && m.upper < 0.06);
        let wide = model
            .miss_bound(
                0.05,
                Some(NoiseReference {
                    negatives: 100,
                    missed: 10,
                    sentences: 800,
                }),
            )
            .unwrap();
        assert!(wide.upper > m.upper);
        assert_eq!(wide.binding_tier, 1);
        assert!((risk_bound(0.03, m.upper).unwrap() - (0.03 + m.upper)).abs() < 1e-12);
        assert_eq!(risk_bound(0.9, 0.5).unwrap(), 1.0);
        assert!(risk_bound(-0.1, 0.1).is_err());
    }

    #[test]
    fn rereview_flags_labels_that_the_others_contradict() {
        let good = ControlTally {
            true_positive: 400,
            true_negative: 400,
            natural: 60,
            ..ControlTally::default()
        };
        let items: Vec<Item> = (0..2)
            .map(|_| Item {
                group: 0,
                audit: true,
            })
            .collect();
        let mk = |item, labeller, supported| Vote {
            item,
            labeller,
            supported,
            blind: true,
        };
        let votes = [
            mk(0, 0, true),
            mk(0, 1, true),
            mk(0, 2, false),
            mk(1, 0, true),
            mk(1, 1, true),
            mk(1, 2, true),
        ];
        let model = fit(&items, &votes, &[good, good, good], &FitOptions::default()).unwrap();
        assert_eq!(model.rereview(0.2).unwrap(), vec![0]);
        let external = rereview_external(&[(0, true), (1, true)], &[0.05, 0.9], 0.2).unwrap();
        assert_eq!(external, vec![0]);
        assert!(rereview_external(&[(5, true)], &[0.5], 0.2).is_err());
    }

    fn population(n: usize, seed: u64) -> (Vec<f64>, Vec<f64>) {
        let mut rng = fastrand::Rng::with_seed(seed);
        let y: Vec<f64> = (0..n).map(|_| f64::from(rng.f64() < 0.3)).collect();
        let f: Vec<f64> = y
            .iter()
            .map(|&yi| {
                if rng.f64() < 0.85 {
                    yi * 0.8 + 0.1
                } else {
                    0.9 - yi * 0.8
                }
            })
            .collect();
        (y, f)
    }

    #[test]
    fn horvitz_thompson_and_active_inference_are_unbiased_over_audit_and_active_draws() {
        let n = 4000;
        let (y, f) = population(n, 5);
        let truth = y.iter().sum::<f64>() / n as f64;
        let mut ht = 0.0;
        let mut ai = 0.0;
        let reps = 300;
        let mut rng = fastrand::Rng::with_seed(99);
        for _ in 0..reps {
            let units: Vec<Unit> = (0..n)
                .map(|i| {
                    let audit_p = 0.05;
                    let active_p = (0.5 * (1.0 - (2.0 * f[i] - 1.0).abs())).clamp(0.001, 1.0);
                    let drawn_audit = rng.f64() < audit_p;
                    let drawn_active = rng.f64() < active_p;
                    Unit {
                        inclusion: total_inclusion(audit_p, active_p),
                        drawn: drawn_audit || drawn_active,
                        label: Some(y[i]),
                        prediction: f[i],
                    }
                })
                .collect();
            let audit_only: Vec<Unit> = units
                .iter()
                .map(|u| Unit {
                    inclusion: 0.05,
                    drawn: rng.f64() < 0.05,
                    ..*u
                })
                .collect();
            ht += horvitz_thompson(&audit_only, 0.95).unwrap().estimate;
            ai += active_inference(&units, 0.95).unwrap().estimate;
        }
        assert!(
            (ht / reps as f64 - truth).abs() < 0.01,
            "{} vs {truth}",
            ht / reps as f64
        );
        assert!(
            (ai / reps as f64 - truth).abs() < 0.01,
            "{} vs {truth}",
            ai / reps as f64
        );
    }

    #[test]
    fn active_inference_has_lower_variance_than_audit_only_with_a_good_predictor() {
        let n = 5000;
        let (y, f) = population(n, 8);
        let mut rng = fastrand::Rng::with_seed(4);
        let units: Vec<Unit> = (0..n)
            .map(|i| Unit {
                inclusion: 0.1,
                drawn: rng.f64() < 0.1,
                label: Some(y[i]),
                prediction: f[i],
            })
            .collect();
        let ht = horvitz_thompson(&units, 0.95).unwrap();
        let ai = active_inference(&units, 0.95).unwrap();
        assert!(ai.std_error < ht.std_error);
        assert_eq!(ht.drawn, ai.drawn);
        assert_eq!(ht.population, n);
    }

    #[test]
    fn estimators_reject_bad_inputs() {
        let bad = [Unit {
            inclusion: 0.0,
            drawn: false,
            label: None,
            prediction: 0.5,
        }];
        assert!(horvitz_thompson(&bad, 0.95).is_err());
        assert!(active_inference(&[], 0.95).is_err());
        let ok = [Unit {
            inclusion: 0.5,
            drawn: true,
            label: Some(2.0),
            prediction: 0.5,
        }];
        assert!(active_inference(&ok, 0.95).is_err());
        assert!((total_inclusion(0.02, 0.0) - 0.02).abs() < 1e-12);
        assert!((total_inclusion(0.5, 0.5) - 0.75).abs() < 1e-12);
    }

    #[test]
    fn audit_ppi_delegates_to_ppi_mean() {
        let y = [1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0];
        let f = [0.9, 0.2, 0.8, 0.7, 0.1, 0.3, 0.9, 0.2];
        let all: Vec<f64> = f.iter().chain(&f).copied().collect();
        let a = audit_ppi(&y, &f, &all, 0.95).unwrap();
        let b = ppi_mean(&y, &f, &all, 0.95).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn analyse_bundles_decisions_agreement_and_flags() {
        let good = ControlTally {
            true_positive: 400,
            true_negative: 400,
            natural: 60,
            ..ControlTally::default()
        };
        let items = [
            Item {
                group: 0,
                audit: true,
            },
            Item {
                group: 0,
                audit: true,
            },
        ];
        let votes = [
            Vote {
                item: 0,
                labeller: 0,
                supported: true,
                blind: true,
            },
            Vote {
                item: 0,
                labeller: 1,
                supported: true,
                blind: true,
            },
            Vote {
                item: 1,
                labeller: 0,
                supported: false,
                blind: true,
            },
        ];
        let context = [
            ItemContext {
                champion_supported: Some(false),
                excluded: false,
            },
            ItemContext {
                champion_supported: Some(true),
                excluded: false,
            },
        ];
        let a = analyse(
            &items,
            &context,
            &votes,
            &[good, good],
            &Settings::default(),
        )
        .unwrap();
        assert_eq!(a.decisions[0], Decision::Trusted { supported: true });
        assert_eq!(a.decisions[1], Decision::Trusted { supported: false });
        assert_eq!(a.agreement.doubly_labelled, 1);
        assert!(a.miss_bound.is_err());
        assert!(
            analyse(
                &items,
                &context[..1],
                &votes,
                &[good, good],
                &Settings::default()
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_out_of_range_indices_and_options() {
        let items = [Item {
            group: 0,
            audit: true,
        }];
        let bad = [Vote {
            item: 3,
            labeller: 0,
            supported: true,
            blind: true,
        }];
        assert!(
            fit(
                &items,
                &bad,
                &[ControlTally::default()],
                &FitOptions::default()
            )
            .is_err()
        );
        let bad = [Vote {
            item: 0,
            labeller: 2,
            supported: true,
            blind: true,
        }];
        assert!(
            fit(
                &items,
                &bad,
                &[ControlTally::default()],
                &FitOptions::default()
            )
            .is_err()
        );
        let options = FitOptions {
            pessimism: 1.5,
            ..FitOptions::default()
        };
        assert!(fit(&items, &[], &[], &options).is_err());
    }

    #[test]
    fn duplicate_votes_keep_the_latest() {
        let items = [Item {
            group: 0,
            audit: true,
        }];
        let votes = [
            Vote {
                item: 0,
                labeller: 0,
                supported: true,
                blind: true,
            },
            Vote {
                item: 0,
                labeller: 0,
                supported: false,
                blind: true,
            },
        ];
        let model = fit(
            &items,
            &votes,
            &[ControlTally::default()],
            &FitOptions::default(),
        )
        .unwrap();
        assert_eq!(model.votes_for(0).len(), 1);
        assert!(!model.votes_for(0)[0].supported);
    }

    fn counts(per_class: u64, sens: f64, spec: f64) -> BandCounts {
        let tp = (per_class as f64 * sens).round() as u64;
        let tn = (per_class as f64 * spec).round() as u64;
        BandCounts {
            true_positive: tp,
            false_negative: per_class - tp,
            true_negative: tn,
            false_positive: per_class - tn,
        }
    }

    fn tally_of(bands: &[BandCounts; BANDS]) -> ControlTally {
        let mut t = ControlTally {
            natural: 100,
            ..ControlTally::default()
        };
        for b in bands {
            t.true_positive += b.true_positive;
            t.false_negative += b.false_negative;
            t.true_negative += b.true_negative;
            t.false_positive += b.false_positive;
        }
        t
    }

    struct Draw(u64);

    impl Draw {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 11) as f64 / (1_u64 << 53) as f64
        }
    }

    #[test]
    fn bands_follow_the_distance_from_the_cut() {
        assert_eq!(band_of_score(0.99, 0.5), 0);
        assert_eq!(band_of_score(0.01, 0.5), 0);
        assert_eq!(band_of_score(0.85, 0.5), 0);
        assert_eq!(band_of_score(0.80, 0.5), 1);
        assert_eq!(band_of_score(0.20, 0.5), 1);
        assert_eq!(band_of_score(0.64, 0.5), 2);
        assert_eq!(band_of_score(0.5, 0.5), 2);
        assert_eq!(band_of_score(0.36, 0.5), 2);
        assert_eq!(band_of_score(f64::NAN, 0.5), 0);
    }

    #[test]
    fn the_band_follows_the_cut_of_the_tier_not_a_fixed_half() {
        assert_eq!(band_of_score(0.55, 0.5), 2);
        assert_eq!(band_of_score(0.55, 0.6), 2);
        assert_eq!(band_of_score(0.75, 0.5), 1);
        assert_eq!(band_of_score(0.75, 0.6), 1);
        assert_eq!(band_of_score(0.7, 0.5), 1);
        assert_eq!(band_of_score(0.7, 0.6), 2);
        assert_eq!(band_of_score(0.95, 0.6), 0);
        assert_eq!(band_of_score(0.2, 0.6), 1);
        assert_eq!(band_of_score(0.5, 0.6), 2);
        assert_eq!(band_of_score(0.0, 0.6), 0);
        assert!((band_margin(0.8, 0.6) - 0.25).abs() < 1e-12);
        assert_eq!(band_of_score(0.5, 1.0), 1);
    }

    #[test]
    fn without_bands_the_banded_fit_is_the_plain_fit() {
        let items: Vec<Item> = (0..12)
            .map(|i| Item {
                group: i % 2,
                audit: i % 3 == 0,
            })
            .collect();
        let votes: Vec<Vote> = (0..12)
            .flat_map(|i| {
                (0..2).map(move |j| Vote {
                    item: i,
                    labeller: j,
                    supported: (i + j) % 3 != 0,
                    blind: true,
                })
            })
            .collect();
        let tally = ControlTally {
            true_positive: 18,
            false_negative: 2,
            true_negative: 17,
            false_positive: 3,
            natural: 0,
        };
        let plain = fit(&items, &votes, &[tally, tally], &FitOptions::default()).unwrap();
        let empty = BandData {
            item_bands: vec![Some(1); items.len()],
            controls: vec![[BandCounts::default(); BANDS]; 2],
        };
        let banded = fit_with_bands(
            &items,
            &votes,
            &[tally, tally],
            Some(&empty),
            &FitOptions::default(),
        )
        .unwrap();
        assert!(!banded.banded);
        assert_eq!(plain.posterior, banded.posterior);
        assert_eq!(plain.pessimistic, banded.pessimistic);
        assert_eq!(plain.reliability, banded.reliability);
        assert_eq!(plain.prevalence, banded.prevalence);
        let none = fit_with_bands(
            &items,
            &votes,
            &[tally, tally],
            None,
            &FitOptions::default(),
        )
        .unwrap();
        assert_eq!(plain.reliability, none.reliability);
    }

    #[test]
    fn band_data_must_match_the_inputs() {
        let items = [Item {
            group: 0,
            audit: true,
        }];
        let controls = [ControlTally::default()];
        let short = BandData {
            item_bands: vec![],
            controls: vec![[BandCounts::default(); BANDS]],
        };
        assert!(
            fit_with_bands(&items, &[], &controls, Some(&short), &FitOptions::default()).is_err()
        );
        let wrong = BandData {
            item_bands: vec![Some(BANDS)],
            controls: vec![[BandCounts::default(); BANDS]],
        };
        assert!(
            fit_with_bands(&items, &[], &controls, Some(&wrong), &FitOptions::default()).is_err()
        );
    }

    #[test]
    fn the_band_model_recovers_simulated_per_band_reliabilities() {
        let truth_sens = [0.98, 0.90, 0.74];
        let truth_spec = [0.97, 0.92, 0.78];
        let bands: [BandCounts; BANDS] =
            std::array::from_fn(|k| counts(300, truth_sens[k], truth_spec[k]));
        let items = [Item {
            group: 0,
            audit: true,
        }];
        let with_item = BandData {
            item_bands: vec![Some(2)],
            controls: vec![bands],
        };
        let model = fit_with_bands(
            &items,
            &[],
            &[tally_of(&bands)],
            Some(&with_item),
            &FitOptions::default(),
        )
        .unwrap();
        assert!(model.banded);
        let r = model.reliability[0].bands.unwrap();
        for k in 0..BANDS {
            assert!((r[k].sensitivity - truth_sens[k]).abs() < 0.03, "{k}");
            assert!((r[k].specificity - truth_spec[k]).abs() < 0.03, "{k}");
            assert!(r[k].sensitivity_lo < r[k].sensitivity);
        }
        assert!(r[0].weight_sensitivity > r[1].weight_sensitivity);
        assert!(r[1].weight_sensitivity > r[2].weight_sensitivity);
        assert!(r[0].weighted && r[1].weighted);
        assert!(!r[2].weighted);
    }

    #[test]
    fn easy_controls_cannot_vouch_for_a_labeller_on_hard_claims() {
        let bands = [
            counts(400, 0.99, 0.99),
            counts(30, 0.85, 0.85),
            counts(20, 0.70, 0.70),
        ];
        let tally = tally_of(&bands);
        let items = [
            Item {
                group: 0,
                audit: true,
            },
            Item {
                group: 0,
                audit: true,
            },
        ];
        let votes = [
            Vote {
                item: 0,
                labeller: 0,
                supported: true,
                blind: true,
            },
            Vote {
                item: 1,
                labeller: 0,
                supported: true,
                blind: true,
            },
        ];
        let data = BandData {
            item_bands: vec![Some(0), Some(2)],
            controls: vec![bands],
        };
        let pooled = fit(&items, &votes, &[tally], &FitOptions::default()).unwrap();
        let banded = fit_with_bands(
            &items,
            &votes,
            &[tally],
            Some(&data),
            &FitOptions::default(),
        )
        .unwrap();
        assert!((pooled.pessimistic[0] - pooled.pessimistic[1]).abs() < 1e-12);
        assert!((banded.pessimistic[0] - pooled.pessimistic[0]).abs() < 0.05);
        assert!(!banded.reliability[0].bands.unwrap()[2].weighted);
        let easy = banded.decide(0, None, false, 0.95).unwrap();
        let hard = banded.decide(1, None, false, 0.95).unwrap();
        assert_eq!(easy, Decision::Trusted { supported: true });
        assert_eq!(hard, Decision::Pending);
        let flat = pooled.decide(1, None, false, 0.95).unwrap();
        assert_eq!(flat, Decision::Trusted { supported: true });
    }

    #[test]
    fn two_banded_labellers_recover_band_accuracy_from_votes_and_controls() {
        let truth = [0.97, 0.88, 0.75];
        let mut rng = Draw(7);
        let mut items = Vec::new();
        let mut item_bands = Vec::new();
        let mut votes = Vec::new();
        let mut hits = [0_u32; BANDS];
        let mut totals = [0_u32; BANDS];
        for i in 0..1500 {
            let k = i % BANDS;
            let truth_supported = rng.next() < 0.5;
            items.push(Item {
                group: 0,
                audit: true,
            });
            item_bands.push(Some(k));
            for j in 0..2 {
                let correct = rng.next() < truth[k];
                if j == 0 {
                    totals[k] += 1;
                    hits[k] += u32::from(correct);
                }
                votes.push(Vote {
                    item: i,
                    labeller: j,
                    supported: if correct {
                        truth_supported
                    } else {
                        !truth_supported
                    },
                    blind: true,
                });
            }
        }
        let bands: [BandCounts; BANDS] = std::array::from_fn(|k| counts(60, truth[k], truth[k]));
        let tally = tally_of(&bands);
        let data = BandData {
            item_bands,
            controls: vec![bands, bands],
        };
        let model = fit_with_bands(
            &items,
            &votes,
            &[tally, tally],
            Some(&data),
            &FitOptions::default(),
        )
        .unwrap();
        assert!(model.converged);
        let r = model.reliability[0].bands.unwrap();
        for k in 0..BANDS {
            assert!((r[k].sensitivity - truth[k]).abs() < 0.05, "{k}");
            assert!((r[k].specificity - truth[k]).abs() < 0.05, "{k}");
        }
        assert!(r[0].sensitivity > r[1].sensitivity && r[1].sensitivity > r[2].sensitivity);
    }
}
