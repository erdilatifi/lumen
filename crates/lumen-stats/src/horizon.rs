use crate::StatsError;
use crate::monitor::{Design, FixedBet};
use crate::special::probability;

const GRID: f64 = 0.001;
const WINDOW_BUDGET: f64 = 0.045;
const TAIL_DELTA: f64 = 0.005;
const TAIL_MULT: f64 = 3.0;
const H_MAX: f64 = 50.0;
const H_TOLERANCE: f64 = 1e-4;
const MAX_HORIZON: u64 = 100_000;
const FLOOR_SLACK: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HorizonDesign {
    pub null_mean: f64,
    pub multiplier: f64,
    pub alternative: f64,
    pub gamma: f64,
    pub horizon: u64,
    pub h: f64,
    pub up: f64,
    pub down: f64,
    pub window_bound: f64,
    pub tail_bound: f64,
    pub tail: Design,
}

struct Steps {
    null_mean: f64,
    up: f64,
    down: f64,
    gamma: f64,
    horizon: u64,
}

impl Steps {
    fn new(null_mean: f64, multiplier: f64, gamma: f64, horizon: u64) -> Result<Self, StatsError> {
        probability("null_mean", null_mean)?;
        if !multiplier.is_finite() || multiplier <= 1.0 {
            return Err(StatsError::InvalidArgument {
                name: "multiplier",
                value: multiplier,
            });
        }
        let alternative = multiplier * null_mean;
        probability("alternative", alternative)?;
        if !gamma.is_finite() || gamma < 0.0 {
            return Err(StatsError::InvalidArgument {
                name: "gamma",
                value: gamma,
            });
        }
        if horizon == 0 || horizon > MAX_HORIZON {
            return Err(StatsError::InvalidArgument {
                name: "horizon",
                value: horizon as f64,
            });
        }
        Ok(Self {
            null_mean,
            up: multiplier.ln(),
            down: ((1.0 - alternative) / (1.0 - null_mean)).ln(),
            gamma,
            horizon,
        })
    }

    fn threshold(&self, h: f64, t: u64) -> f64 {
        h + self.gamma * (1.0 - t as f64 / self.horizon as f64)
    }

    fn window_bound(&self, h: f64) -> f64 {
        let up = (self.up / GRID).ceil() as usize;
        let down = (-self.down / GRID).floor() as usize;
        let mut mass = vec![1.0_f64];
        let mut next = Vec::new();
        let mut alarmed = 0.0_f64;
        let mut live = 0..=0usize;
        for t in 0..self.horizon {
            let cut = (((self.threshold(h, t) / GRID) - FLOOR_SLACK).floor()).max(0.0) as usize;
            let hi = *live.end() + up;
            next.clear();
            next.resize(hi + 1, 0.0_f64);
            for k in live.clone() {
                let m = mass[k];
                if m == 0.0 {
                    continue;
                }
                next[k + up] += m * self.null_mean;
                next[k.saturating_sub(down)] += m * (1.0 - self.null_mean);
            }
            let mut top_live = 0usize;
            for (k, slot) in next.iter_mut().enumerate() {
                if k >= cut {
                    alarmed += *slot;
                    *slot = 0.0;
                } else if *slot > 0.0 {
                    top_live = k;
                }
            }
            std::mem::swap(&mut mass, &mut next);
            live = 0..=top_live;
        }
        alarmed.min(1.0)
    }
}

impl HorizonDesign {
    pub fn new(
        null_mean: f64,
        multiplier: f64,
        gamma: f64,
        horizon: u64,
    ) -> Result<Self, StatsError> {
        let steps = Steps::new(null_mean, multiplier, gamma, horizon)?;
        if steps.window_bound(H_MAX) > WINDOW_BUDGET {
            return Err(StatsError::NoConvergence);
        }
        let mut lo = 0.0;
        let mut hi = H_MAX;
        while hi - lo > H_TOLERANCE {
            let mid = 0.5 * (lo + hi);
            if steps.window_bound(mid) <= WINDOW_BUDGET {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        Self::build(&steps, multiplier, hi)
    }

    fn build(steps: &Steps, multiplier: f64, h: f64) -> Result<Self, StatsError> {
        let alternative = multiplier * steps.null_mean;
        let tail = Design::new(steps.null_mean, TAIL_MULT * steps.null_mean, TAIL_DELTA)?;
        Ok(Self {
            null_mean: steps.null_mean,
            multiplier,
            alternative,
            gamma: steps.gamma,
            horizon: steps.horizon,
            h,
            up: steps.up,
            down: steps.down,
            window_bound: steps.window_bound(h),
            tail_bound: tail.false_alarm,
            tail,
        })
    }

    pub fn lifetime_bound(&self) -> f64 {
        self.window_bound + self.tail_bound
    }

    pub fn threshold(&self, t: u64) -> f64 {
        self.h + self.gamma * (1.0 - t as f64 / self.horizon as f64)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HorizonMonitor {
    design: HorizonDesign,
    score: f64,
    tail: FixedBet,
    steps: u64,
    alarm: Option<u64>,
}

impl HorizonMonitor {
    pub fn new(design: &HorizonDesign) -> Self {
        Self {
            design: *design,
            score: 0.0,
            tail: FixedBet::new(&design.tail),
            steps: 0,
            alarm: None,
        }
    }

    pub fn observe(&mut self, flagged: bool) -> bool {
        if self.alarm.is_some() {
            return true;
        }
        let t = self.steps;
        self.steps += 1;
        let crossed = if t < self.design.horizon {
            let step = if flagged {
                self.design.up
            } else {
                self.design.down
            };
            self.score = (self.score + step).max(0.0);
            self.score >= self.design.threshold(t)
        } else {
            self.tail.observe(flagged)
        };
        if crossed {
            self.alarm = Some(self.steps);
        }
        crossed
    }

    pub fn steps(&self) -> u64 {
        self.steps
    }

    pub fn alarm(&self) -> Option<u64> {
        self.alarm
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alarm_probability(null_mean: f64, multiplier: f64, gamma: f64, horizon: u32, h: f64) -> f64 {
        let up = multiplier.ln();
        let down = ((1.0 - multiplier * null_mean) / (1.0 - null_mean)).ln();
        let mut total = 0.0;
        for bits in 0..(1u32 << horizon) {
            let mut score = 0.0_f64;
            let mut weight = 1.0_f64;
            let mut alarmed = false;
            for t in 0..horizon {
                let hit = bits >> t & 1 == 1;
                weight *= if hit { null_mean } else { 1.0 - null_mean };
                score = (score + if hit { up } else { down }).max(0.0);
                if score >= h + gamma * (1.0 - f64::from(t) / f64::from(horizon)) {
                    alarmed = true;
                }
            }
            if alarmed {
                total += weight;
            }
        }
        total
    }

    #[test]
    fn window_bound_sandwiches_exact_enumeration() {
        for null_mean in [0.05, 0.10] {
            for multiplier in [2.0, 4.0] {
                for gamma in [0.0, 2.0] {
                    for horizon in [8u32, 12, 16] {
                        let bound = Steps::new(null_mean, multiplier, gamma, u64::from(horizon))
                            .unwrap()
                            .window_bound(1.0);
                        let lowered = 1.0 - f64::from(horizon + 1) * GRID;
                        let lower = alarm_probability(null_mean, multiplier, gamma, horizon, 1.0);
                        let upper =
                            alarm_probability(null_mean, multiplier, gamma, horizon, lowered);
                        assert!(
                            lower - 1e-9 <= bound,
                            "{null_mean} {multiplier} {gamma} {horizon}: {lower} > {}",
                            bound
                        );
                        assert!(
                            bound <= upper + 1e-9,
                            "{null_mean} {multiplier} {gamma} {horizon}: {} > {upper}",
                            bound
                        );
                    }
                }
            }
        }
    }

    fn every_setting_meets_the_budget(null_mean: f64, horizon: u64) {
        for multiplier in [1.5, 2.0, 3.0, 4.0] {
            for gamma in [0.0, 1.0, 2.0, 4.0, 6.0, 8.0] {
                let design = HorizonDesign::new(null_mean, multiplier, gamma, horizon).unwrap();
                let label = format!("{null_mean} {horizon} {multiplier} {gamma}");
                let steps = Steps::new(null_mean, multiplier, gamma, horizon).unwrap();
                assert_eq!(design.window_bound, steps.window_bound(design.h), "{label}");
                assert!(design.window_bound <= WINDOW_BUDGET, "{label}");
                assert!(design.lifetime_bound() <= 0.05, "{label}");
                if design.h >= 2.0 * H_TOLERANCE {
                    let below = steps.window_bound(design.h - 2.0 * H_TOLERANCE);
                    assert!(below > WINDOW_BUDGET, "{label}");
                }
            }
        }
    }

    #[test]
    fn calibration_meets_the_budget_at_base_5_and_15_labels() {
        every_setting_meets_the_budget(0.05, 15);
    }

    #[test]
    fn calibration_meets_the_budget_at_base_5_and_50_labels() {
        every_setting_meets_the_budget(0.05, 50);
    }

    #[test]
    fn calibration_meets_the_budget_at_base_5_and_100_labels() {
        every_setting_meets_the_budget(0.05, 100);
    }

    #[test]
    fn calibration_meets_the_budget_at_base_5_and_200_labels() {
        every_setting_meets_the_budget(0.05, 200);
    }

    #[test]
    fn calibration_meets_the_budget_at_base_5_and_400_labels() {
        every_setting_meets_the_budget(0.05, 400);
    }

    #[test]
    fn calibration_meets_the_budget_at_base_10_and_15_labels() {
        every_setting_meets_the_budget(0.10, 15);
    }

    #[test]
    fn calibration_meets_the_budget_at_base_10_and_50_labels() {
        every_setting_meets_the_budget(0.10, 50);
    }

    #[test]
    fn calibration_meets_the_budget_at_base_10_and_100_labels() {
        every_setting_meets_the_budget(0.10, 100);
    }

    #[test]
    fn calibration_meets_the_budget_at_base_10_and_200_labels() {
        every_setting_meets_the_budget(0.10, 200);
    }

    #[test]
    fn calibration_meets_the_budget_at_base_10_and_400_labels() {
        every_setting_meets_the_budget(0.10, 400);
    }

    #[test]
    fn a_very_high_early_threshold_needs_no_extra_memory() {
        for gamma in [1e12, f64::MAX] {
            let design = HorizonDesign::new(0.05, 2.0, gamma, 20).unwrap();
            assert!(design.window_bound <= WINDOW_BUDGET, "{gamma}");
            let mut monitor = HorizonMonitor::new(&design);
            for _ in 0..20 {
                assert!(!monitor.observe(true), "{gamma}");
            }
        }
    }

    #[test]
    fn default_design_matches_the_prototype() {
        let design = HorizonDesign::new(0.05, 2.0, 4.0, 400).unwrap();
        assert!((design.h - 3.617).abs() < 0.01, "{}", design.h);
        assert!(design.window_bound > 0.0444 && design.window_bound <= 0.045);
    }

    fn lcg(seed: u64) -> impl FnMut() -> u64 {
        let mut state = seed;
        move || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            state >> 33
        }
    }

    #[test]
    fn monitor_follows_a_direct_recurrence() {
        for gamma in [2.0, 8.0] {
            follows_a_direct_recurrence(&HorizonDesign::new(0.10, 2.0, gamma, 30).unwrap());
        }
    }

    fn follows_a_direct_recurrence(design: &HorizonDesign) {
        let mut next = lcg(7);
        let mut in_window = 0;
        let mut in_tail = 0;
        for run in 0..20 {
            let rate = 0.05 + 0.03 * f64::from(run);
            let labels: Vec<bool> = (0..90)
                .map(|_| (next() % 10_000) as f64 / 10_000.0 < rate)
                .collect();
            let mut monitor = HorizonMonitor::new(design);
            let mut score = 0.0_f64;
            let mut tail = FixedBet::new(&design.tail);
            let mut expected: Option<u64> = None;
            for (t, &x) in labels.iter().enumerate() {
                let t = t as u64;
                let crossed = if t < design.horizon {
                    score = (score + if x { design.up } else { design.down }).max(0.0);
                    score >= design.h + design.gamma * (1.0 - t as f64 / design.horizon as f64)
                } else {
                    tail.observe(x)
                };
                if expected.is_none() && crossed {
                    expected = Some(t + 1);
                }
                let seen = monitor.observe(x);
                assert_eq!(seen, expected.is_some(), "run {run} label {t}");
                assert_eq!(monitor.alarm(), expected, "run {run} label {t}");
            }
            match expected {
                Some(step) if step <= design.horizon => in_window += 1,
                Some(_) => in_tail += 1,
                None => {}
            }
        }
        assert!(in_window > 0 && in_tail > 0, "{in_window} {in_tail}");
    }

    #[test]
    fn tail_alarms_where_the_shipped_monitor_does() {
        let design = HorizonDesign::new(0.05, 2.0, 4.0, 40).unwrap();
        let mut shipped = FixedBet::new(&Design::new(0.05, 3.0 * 0.05, 0.005).unwrap());
        while !shipped.observe(true) {}
        let expected = design.horizon + shipped.steps();
        let mut monitor = HorizonMonitor::new(&design);
        for _ in 0..design.horizon {
            assert!(!monitor.observe(false));
        }
        while !monitor.observe(true) {}
        assert_eq!(monitor.alarm(), Some(expected));
    }

    #[test]
    fn an_alarm_stays() {
        let design = HorizonDesign::new(0.05, 2.0, 0.0, 20).unwrap();
        let mut monitor = HorizonMonitor::new(&design);
        while !monitor.observe(true) {}
        let at = monitor.alarm();
        assert!(monitor.observe(false));
        assert_eq!(monitor.alarm(), at);
    }

    #[test]
    fn invalid_arguments_are_refused() {
        for (p0, mult, gamma, horizon) in [
            (0.0, 2.0, 1.0, 10),
            (1.0, 2.0, 1.0, 10),
            (f64::NAN, 2.0, 1.0, 10),
            (0.05, 1.0, 1.0, 10),
            (0.05, 0.5, 1.0, 10),
            (0.05, f64::NAN, 1.0, 10),
            (0.6, 2.0, 1.0, 10),
            (0.05, 2.0, -0.1, 10),
            (0.05, 2.0, f64::INFINITY, 10),
            (0.05, 2.0, 1.0, 0),
            (0.05, 2.0, 1.0, MAX_HORIZON + 1),
        ] {
            assert!(
                HorizonDesign::new(p0, mult, gamma, horizon).is_err(),
                "{p0} {mult} {gamma} {horizon}"
            );
        }
    }
}
