use crate::StatsError;
use crate::special::probability;

pub const DETECTION: f64 = 0.9;
pub const MAX_WINDOW: u64 = 100_000;
pub const BET_FRACTIONS: [f64; 6] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
const RESIDUAL: f64 = 1e-8;
const PRUNE: f64 = 1e-18;
const MAX_STEPS: u64 = 2_000_000;
const TOLERANCE: f64 = 1e-4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Design {
    pub null_mean: f64,
    pub alternative: f64,
    pub delta: f64,
    pub bet: f64,
    pub log_threshold: f64,
    pub false_alarm: f64,
    pub window: u64,
    pub power: f64,
}

impl Design {
    pub fn new(null_mean: f64, alternative: f64, delta: f64) -> Result<Self, StatsError> {
        probability("null_mean", null_mean)?;
        probability("alternative", alternative)?;
        probability("delta", delta)?;
        if alternative <= null_mean {
            return Err(StatsError::InvalidArgument {
                name: "alternative",
                value: alternative,
            });
        }
        let kelly = (alternative - null_mean) / (null_mean * (1.0 - null_mean));
        let mut best: Option<Design> = None;
        for fraction in BET_FRACTIONS {
            let bet = kelly * fraction;
            let (log_threshold, false_alarm) = calibrate(null_mean, bet, delta)?;
            let Some((window, power)) = detection(null_mean, alternative, bet, log_threshold)?
            else {
                continue;
            };
            if best.is_none_or(|b| window < b.window) {
                best = Some(Design {
                    null_mean,
                    alternative,
                    delta,
                    bet,
                    log_threshold,
                    false_alarm,
                    window,
                    power,
                });
            }
        }
        best.ok_or(StatsError::NoDetection { within: MAX_WINDOW })
    }

    pub fn alarm_e_value(&self) -> f64 {
        self.log_threshold.exp()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Passage {
    pub crossed: Vec<f64>,
    pub residual: f64,
}

pub fn first_passage(
    null_mean: f64,
    rate: f64,
    bet: f64,
    log_threshold: f64,
    horizon: u64,
) -> Result<Passage, StatsError> {
    let mut walk = Walk::new(null_mean, rate, bet, log_threshold)?;
    let mut crossed = Vec::with_capacity(horizon as usize);
    for _ in 0..horizon {
        walk.step();
        crossed.push(walk.crossed);
    }
    Ok(Passage {
        crossed,
        residual: walk.residual(),
    })
}

pub fn lifetime_false_alarm(
    null_mean: f64,
    bet: f64,
    log_threshold: f64,
) -> Result<f64, StatsError> {
    let mut walk = Walk::new(null_mean, null_mean, bet, log_threshold)?;
    loop {
        walk.step();
        let residual = walk.residual();
        if residual < RESIDUAL {
            return Ok(walk.crossed + residual);
        }
        if walk.steps >= MAX_STEPS {
            return Err(StatsError::NoConvergence);
        }
    }
}

fn calibrate(null_mean: f64, bet: f64, delta: f64) -> Result<(f64, f64), StatsError> {
    let mut hi = (1.0 / delta).ln();
    let mut bound = lifetime_false_alarm(null_mean, bet, hi)?;
    let mut lo = 0.0;
    while hi - lo > TOLERANCE {
        let mid = 0.5 * (lo + hi);
        let at = lifetime_false_alarm(null_mean, bet, mid)?;
        if at <= delta {
            hi = mid;
            bound = at;
        } else {
            lo = mid;
        }
    }
    Ok((hi, bound))
}

fn detection(
    null_mean: f64,
    rate: f64,
    bet: f64,
    log_threshold: f64,
) -> Result<Option<(u64, f64)>, StatsError> {
    let mut walk = Walk::new(null_mean, rate, bet, log_threshold)?;
    while walk.steps < MAX_WINDOW {
        walk.step();
        if walk.crossed >= DETECTION {
            return Ok(Some((walk.steps, walk.crossed)));
        }
    }
    Ok(None)
}

struct Walk {
    rate: f64,
    up: f64,
    down: f64,
    log_threshold: f64,
    low: usize,
    mass: Vec<f64>,
    steps: u64,
    crossed: f64,
    pruned: f64,
}

impl Walk {
    fn new(null_mean: f64, rate: f64, bet: f64, log_threshold: f64) -> Result<Self, StatsError> {
        probability("null_mean", null_mean)?;
        probability("rate", rate)?;
        if !(bet > 0.0 && bet * null_mean < 1.0) {
            return Err(StatsError::InvalidArgument {
                name: "bet",
                value: bet,
            });
        }
        if !(log_threshold > 0.0 && log_threshold.is_finite()) {
            return Err(StatsError::InvalidArgument {
                name: "log_threshold",
                value: log_threshold,
            });
        }
        Ok(Self {
            rate,
            up: (1.0 + bet * (1.0 - null_mean)).ln(),
            down: (1.0 - bet * null_mean).ln(),
            log_threshold,
            low: 0,
            mass: vec![1.0],
            steps: 0,
            crossed: 0.0,
            pruned: 0.0,
        })
    }

    fn log_wealth(&self, steps: u64, ones: usize) -> f64 {
        ones as f64 * self.up + (steps - ones as u64) as f64 * self.down
    }

    fn step(&mut self) {
        let steps = self.steps + 1;
        let mut next = vec![0.0; self.mass.len() + 1];
        for (offset, &p) in self.mass.iter().enumerate() {
            if p == 0.0 {
                continue;
            }
            next[offset] += p * (1.0 - self.rate);
            let up = p * self.rate;
            if self.log_wealth(steps, self.low + offset + 1) >= self.log_threshold {
                self.crossed += up;
            } else {
                next[offset + 1] += up;
            }
        }
        for p in next.iter_mut().filter(|p| **p > 0.0 && **p < PRUNE) {
            self.pruned += *p;
            *p = 0.0;
        }
        let lead = next.iter().take_while(|p| **p == 0.0).count();
        let tail = next.iter().rev().take_while(|p| **p == 0.0).count();
        let keep = next.len().saturating_sub(lead + tail).max(1);
        self.low += lead.min(next.len() - 1);
        self.mass = next.into_iter().skip(lead).take(keep).collect();
        if self.mass.is_empty() {
            self.mass.push(0.0);
        }
        self.steps = steps;
    }

    fn residual(&self) -> f64 {
        let alive: f64 = self
            .mass
            .iter()
            .enumerate()
            .map(|(offset, p)| {
                p * (self.log_wealth(self.steps, self.low + offset) - self.log_threshold).exp()
            })
            .sum();
        alive + self.pruned
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FixedBet {
    null_mean: f64,
    bet: f64,
    log_threshold: f64,
    log_wealth: f64,
    steps: u64,
    flagged: u64,
    alarm: Option<u64>,
}

impl FixedBet {
    pub fn new(design: &Design) -> Self {
        Self {
            null_mean: design.null_mean,
            bet: design.bet,
            log_threshold: design.log_threshold,
            log_wealth: 0.0,
            steps: 0,
            flagged: 0,
            alarm: None,
        }
    }

    pub fn observe(&mut self, flagged: bool) -> bool {
        let x = if flagged { 1.0 } else { 0.0 };
        self.log_wealth += (1.0 + self.bet * (x - self.null_mean)).ln();
        self.steps += 1;
        self.flagged += u64::from(flagged);
        if self.alarm.is_none() && self.log_wealth >= self.log_threshold {
            self.alarm = Some(self.steps);
        }
        self.alarm.is_some()
    }

    pub fn log_wealth(&self) -> f64 {
        self.log_wealth
    }

    pub fn e_value(&self) -> f64 {
        self.log_wealth.exp()
    }

    pub fn steps(&self) -> u64 {
        self.steps
    }

    pub fn flagged(&self) -> u64 {
        self.flagged
    }

    pub fn alarm(&self) -> Option<u64> {
        self.alarm
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brute_force(null_mean: f64, rate: f64, bet: f64, c: f64, horizon: u32) -> f64 {
        (0..(1u32 << horizon))
            .filter_map(|path| {
                let ones = (0..horizon).map(|i| path >> i & 1 == 1);
                let p: f64 = ones
                    .clone()
                    .map(|one| if one { rate } else { 1.0 - rate })
                    .product();
                let crossed = ones
                    .scan(0.0, |log_wealth: &mut f64, one| {
                        let x = if one { 1.0 } else { 0.0 };
                        *log_wealth += (1.0 + bet * (x - null_mean)).ln();
                        Some(*log_wealth)
                    })
                    .any(|w| w >= c);
                crossed.then_some(p)
            })
            .sum()
    }

    #[test]
    fn first_passage_matches_enumeration() {
        let (null_mean, rate, bet, c) = (0.2, 0.35, 2.0, 1.2);
        let passage = first_passage(null_mean, rate, bet, c, 12).unwrap();
        let exact = brute_force(null_mean, rate, bet, c, 12);
        assert!((passage.crossed[11] - exact).abs() < 1e-12);
    }

    #[test]
    fn crossing_grows_with_the_rate() {
        let low = first_passage(0.05, 0.05, 1.5, 2.7, 200).unwrap();
        let high = first_passage(0.05, 0.15, 1.5, 2.7, 200).unwrap();
        assert!(high.crossed[199] > low.crossed[199]);
        assert!(low.crossed.windows(2).all(|w| w[1] >= w[0]));
    }

    #[test]
    fn ville_threshold_bounds_the_lifetime_rate() {
        let delta: f64 = 0.05;
        let bound = lifetime_false_alarm(0.05, 1.5, (1.0 / delta).ln()).unwrap();
        assert!(bound <= delta);
    }

    #[test]
    fn certified_design_meets_its_targets() {
        let design = Design::new(0.0475, 0.1425, 0.05).unwrap();
        assert!(design.false_alarm <= 0.05);
        assert!(design.log_threshold <= (1.0f64 / 0.05).ln());
        assert!(design.power >= DETECTION);
        assert!(design.window <= 100);
        assert_eq!(design, Design::new(0.0475, 0.1425, 0.05).unwrap());
    }

    #[test]
    fn the_certified_design_is_bit_stable() {
        let null_mean = 0.05 * (1.0 - 0.05);
        let design = Design::new(null_mean, 3.0 * null_mean, 0.05).unwrap();
        assert_eq!(design.bet.to_bits(), 0x3ff7_845e_1178_45e2);
        assert_eq!(design.log_threshold.to_bits(), 0x4005_a07c_da6f_8028);
        assert_eq!(design.false_alarm.to_bits(), 0x3fa9_9905_1a23_9561);
        assert_eq!(design.power.to_bits(), 0x3fec_d516_1944_94a1);
        assert_eq!(design.window, 93);
    }

    #[test]
    fn design_refuses_an_alternative_below_the_null() {
        assert!(Design::new(0.05, 0.04, 0.05).is_err());
    }

    #[test]
    fn fixed_bet_matches_closed_form() {
        let design = Design {
            null_mean: 0.05,
            alternative: 0.15,
            delta: 0.05,
            bet: 1.5,
            log_threshold: 2.686,
            false_alarm: 0.05,
            window: 100,
            power: 0.93,
        };
        let mut bet = FixedBet::new(&design);
        let path = [true, false, false, true, true, false, true];
        for &x in &path {
            bet.observe(x);
        }
        let ones = path.iter().filter(|x| **x).count() as f64;
        let zeros = path.len() as f64 - ones;
        let expected = ones * (1.0f64 + 1.5 * 0.95).ln() + zeros * (1.0f64 - 1.5 * 0.05).ln();
        assert!((bet.log_wealth() - expected).abs() < 1e-12);
        assert_eq!(bet.flagged(), 4);
        assert_eq!(bet.alarm(), Some(7));
    }
}
