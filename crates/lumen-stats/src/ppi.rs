use crate::StatsError;
use crate::special::{normal_quantile, probability};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PpiEstimate {
    pub estimate: f64,
    pub lambda: f64,
    pub std_error: f64,
    pub lower: f64,
    pub upper: f64,
}

pub fn ppi_mean(
    y: &[f64],
    f_labelled: &[f64],
    f_unlabelled: &[f64],
    level: f64,
) -> Result<PpiEstimate, StatsError> {
    probability("level", level)?;
    if y.len() != f_labelled.len() {
        return Err(StatsError::LengthMismatch {
            labelled: y.len(),
            predictions: f_labelled.len(),
        });
    }
    if y.len() < 2 || f_unlabelled.is_empty() {
        return Err(StatsError::EmptySample);
    }
    if let Some(&bad) = y
        .iter()
        .chain(f_labelled)
        .chain(f_unlabelled)
        .find(|v| v.is_nan())
    {
        return Err(StatsError::InvalidObservation(bad));
    }
    let n = y.len() as f64;
    let big_n = f_unlabelled.len() as f64;
    let lambda = lambda(y, f_labelled, f_unlabelled, n, big_n);
    let residual: Vec<f64> = y
        .iter()
        .zip(f_labelled)
        .map(|(yi, fi)| yi - lambda * fi)
        .collect();
    let estimate = lambda * mean(f_unlabelled) + mean(&residual);
    let std_error =
        (lambda * lambda * variance(f_unlabelled) / big_n + variance(&residual) / n).sqrt();
    let half = normal_quantile((1.0 + level) / 2.0)? * std_error;
    Ok(PpiEstimate {
        estimate,
        lambda,
        std_error,
        lower: estimate - half,
        upper: estimate + half,
    })
}

fn lambda(y: &[f64], f_labelled: &[f64], f_unlabelled: &[f64], n: f64, big_n: f64) -> f64 {
    let (mean_y, mean_f) = (mean(y), mean(f_labelled));
    let covariance = y
        .iter()
        .zip(f_labelled)
        .map(|(yi, fi)| (yi - mean_y) * (fi - mean_f))
        .sum::<f64>()
        / n;
    let pooled: Vec<f64> = f_labelled.iter().chain(f_unlabelled).copied().collect();
    let pooled_mean = mean(&pooled);
    let pooled_variance = pooled
        .iter()
        .map(|v| (v - pooled_mean).powi(2))
        .sum::<f64>()
        / (n + big_n - 1.0);
    if pooled_variance == 0.0 {
        return 0.0;
    }
    (covariance / ((1.0 + n / big_n) * pooled_variance)).clamp(0.0, 1.0)
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

fn variance(values: &[f64]) -> f64 {
    let m = mean(values);
    values.iter().map(|v| (v - m).powi(2)).sum::<f64>() / values.len() as f64
}
