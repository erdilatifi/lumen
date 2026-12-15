use crate::StatsError;
use crate::special::{beta_inc, probability};

pub const MAX_REQUIRED_N: u64 = 100_000_000;

pub fn binomial_cdf(k: u64, n: u64, p: f64) -> Result<f64, StatsError> {
    counts(k, n)?;
    probability("p", p)?;
    if k == n {
        return Ok(1.0);
    }
    beta_inc((n - k) as f64, (k + 1) as f64, 1.0 - p)
}

pub fn cp_upper(k: u64, n: u64, delta: f64) -> Result<f64, StatsError> {
    counts(k, n)?;
    probability("delta", delta)?;
    if k == n {
        return Ok(1.0);
    }
    beta_quantile((k + 1) as f64, (n - k) as f64, 1.0 - delta)
}

pub fn cp_lower(k: u64, n: u64, delta: f64) -> Result<f64, StatsError> {
    counts(k, n)?;
    probability("delta", delta)?;
    if k == 0 {
        return Ok(0.0);
    }
    beta_quantile(k as f64, (n - k + 1) as f64, delta)
}

pub fn cp_interval(k: u64, n: u64, level: f64) -> Result<(f64, f64), StatsError> {
    probability("level", level)?;
    let tail = (1.0 - level) / 2.0;
    Ok((cp_lower(k, n, tail)?, cp_upper(k, n, tail)?))
}

pub fn required_n(errors: u64, alpha: f64, delta: f64) -> Result<u64, StatsError> {
    probability("alpha", alpha)?;
    probability("delta", delta)?;
    let passes = |n: u64| binomial_cdf(errors, n, alpha).map(|c| c <= delta);
    let mut lo = errors;
    let mut hi = errors + 1;
    while !passes(hi)? {
        lo = hi;
        hi = hi.saturating_mul(2);
        if hi > MAX_REQUIRED_N {
            return Err(StatsError::SampleTooLarge(MAX_REQUIRED_N));
        }
    }
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if passes(mid)? {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Ok(hi)
}

fn counts(k: u64, n: u64) -> Result<(), StatsError> {
    if n == 0 {
        return Err(StatsError::EmptySample);
    }
    if k > n {
        return Err(StatsError::CountExceedsSample { k, n });
    }
    Ok(())
}

pub(crate) fn beta_quantile(a: f64, b: f64, q: f64) -> Result<f64, StatsError> {
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    loop {
        let mid = 0.5 * (lo + hi);
        if mid <= lo || mid >= hi {
            return Ok(mid);
        }
        if beta_inc(a, b, mid)? < q {
            lo = mid;
        } else {
            hi = mid;
        }
    }
}
