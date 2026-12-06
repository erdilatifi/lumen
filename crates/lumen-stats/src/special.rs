use std::f64::consts::PI;

use crate::StatsError;

const LANCZOS_G: f64 = 7.0;
const LANCZOS: [f64; 9] = [
    0.999_999_999_999_809_9,
    676.520_368_121_885_1,
    -1_259.139_216_722_402_8,
    771.323_428_777_653_1,
    -176.615_029_162_140_6,
    12.507_343_278_686_905,
    -0.138_571_095_265_720_12,
    9.984_369_578_019_572e-6,
    1.505_632_735_149_311_6e-7,
];
const MAX_ITERATIONS: usize = 100_000;
const EPSILON: f64 = 1e-14;
const TINY: f64 = 1e-300;

pub fn ln_gamma(x: f64) -> Result<f64, StatsError> {
    positive("x", x)?;
    Ok(lanczos(x))
}

fn lanczos(x: f64) -> f64 {
    if x < 0.5 {
        return (PI / (PI * x).sin()).ln() - lanczos(1.0 - x);
    }
    let x = x - 1.0;
    let t = x + LANCZOS_G + 0.5;
    let sum = LANCZOS
        .iter()
        .enumerate()
        .skip(1)
        .fold(LANCZOS[0], |acc, (i, c)| acc + c / (x + i as f64));
    0.5 * (2.0 * PI).ln() + (x + 0.5) * t.ln() - t + sum.ln()
}

fn ln_beta(a: f64, b: f64) -> f64 {
    lanczos(a) + lanczos(b) - lanczos(a + b)
}

pub fn beta_inc(a: f64, b: f64, x: f64) -> Result<f64, StatsError> {
    positive("a", a)?;
    positive("b", b)?;
    if !(0.0..=1.0).contains(&x) {
        return Err(StatsError::InvalidArgument {
            name: "x",
            value: x,
        });
    }
    if x == 0.0 || x == 1.0 {
        return Ok(x);
    }
    let front = (a * x.ln() + b * (-x).ln_1p() - ln_beta(a, b)).exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        Ok(front * beta_fraction(a, b, x)? / a)
    } else {
        Ok(1.0 - front * beta_fraction(b, a, 1.0 - x)? / b)
    }
}

fn clamp_tiny(v: f64) -> f64 {
    if v.abs() < TINY { TINY } else { v }
}

fn beta_fraction(a: f64, b: f64, x: f64) -> Result<f64, StatsError> {
    let mut c = 1.0;
    let mut d = 1.0 / clamp_tiny(1.0 - (a + b) * x / (a + 1.0));
    let mut h = d;
    for m in 1..=MAX_ITERATIONS {
        let m = m as f64;
        let even = m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m));
        d = 1.0 / clamp_tiny(1.0 + even * d);
        c = clamp_tiny(1.0 + even / c);
        h *= d * c;
        let odd = -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0));
        d = 1.0 / clamp_tiny(1.0 + odd * d);
        c = clamp_tiny(1.0 + odd / c);
        let step = d * c;
        h *= step;
        if (step - 1.0).abs() < EPSILON {
            return Ok(h);
        }
    }
    Err(StatsError::NoConvergence)
}

pub(crate) fn gamma_p(a: f64, x: f64) -> Result<f64, StatsError> {
    gamma_pq(a, x).map(|(p, _)| p)
}

pub(crate) fn gamma_q(a: f64, x: f64) -> Result<f64, StatsError> {
    gamma_pq(a, x).map(|(_, q)| q)
}

fn gamma_pq(a: f64, x: f64) -> Result<(f64, f64), StatsError> {
    positive("a", a)?;
    if !(x >= 0.0 && x.is_finite()) {
        return Err(StatsError::InvalidArgument {
            name: "x",
            value: x,
        });
    }
    if x == 0.0 {
        return Ok((0.0, 1.0));
    }
    let front = (a * x.ln() - x - lanczos(a)).exp();
    if x < a + 1.0 {
        let p = front * gamma_series(a, x)?;
        Ok((p, 1.0 - p))
    } else {
        let q = front * gamma_fraction(a, x)?;
        Ok((1.0 - q, q))
    }
}

fn gamma_series(a: f64, x: f64) -> Result<f64, StatsError> {
    let mut term = 1.0 / a;
    let mut sum = term;
    for n in 1..=MAX_ITERATIONS {
        term *= x / (a + n as f64);
        sum += term;
        if term.abs() < sum.abs() * EPSILON {
            return Ok(sum);
        }
    }
    Err(StatsError::NoConvergence)
}

fn gamma_fraction(a: f64, x: f64) -> Result<f64, StatsError> {
    let mut b = x + 1.0 - a;
    let mut c = 1.0 / TINY;
    let mut d = 1.0 / b;
    let mut h = d;
    for i in 1..=MAX_ITERATIONS {
        let i = i as f64;
        let an = -i * (i - a);
        b += 2.0;
        d = 1.0 / clamp_tiny(an * d + b);
        c = clamp_tiny(b + an / c);
        let step = d * c;
        h *= step;
        if (step - 1.0).abs() < EPSILON {
            return Ok(h);
        }
    }
    Err(StatsError::NoConvergence)
}

pub(crate) fn normal_cdf(x: f64) -> Result<f64, StatsError> {
    if x.is_nan() {
        return Err(StatsError::InvalidArgument {
            name: "x",
            value: x,
        });
    }
    if x.is_infinite() {
        return Ok(if x > 0.0 { 1.0 } else { 0.0 });
    }
    let half_square = 0.5 * x * x;
    if x < 0.0 {
        Ok(0.5 * gamma_q(0.5, half_square)?)
    } else {
        Ok(0.5 + 0.5 * gamma_p(0.5, half_square)?)
    }
}

pub fn normal_quantile(p: f64) -> Result<f64, StatsError> {
    probability("p", p)?;
    let (mut lo, mut hi) = (-40.0_f64, 40.0_f64);
    loop {
        let mid = 0.5 * (lo + hi);
        if mid <= lo || mid >= hi {
            return Ok(mid);
        }
        if normal_cdf(mid)? < p {
            lo = mid;
        } else {
            hi = mid;
        }
    }
}

pub(crate) fn positive(name: &'static str, value: f64) -> Result<(), StatsError> {
    if value > 0.0 && value.is_finite() {
        Ok(())
    } else {
        Err(StatsError::InvalidArgument { name, value })
    }
}

pub(crate) fn probability(name: &'static str, value: f64) -> Result<(), StatsError> {
    if value > 0.0 && value < 1.0 {
        Ok(())
    } else {
        Err(StatsError::InvalidProbability { name, value })
    }
}
