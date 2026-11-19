use std::sync::Mutex;

use lumen_core::events::StageTimings;

const SMOOTHING: f64 = 0.2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Estimate {
    pub service_ms: f64,
    pub bottleneck_ms: f64,
}

pub struct Admission {
    budget_ms: f64,
    estimate: Mutex<Option<Estimate>>,
}

impl Admission {
    pub fn new(budget_ms: u64) -> Self {
        Self {
            budget_ms: budget_ms as f64,
            estimate: Mutex::new(None),
        }
    }

    pub fn record(&self, t: &StageTimings) {
        let compute = [
            t.embed_ms - t.embed_queue_ms,
            t.rerank_ms - t.rerank_queue_ms,
            t.verify_ms - t.verify_queue_ms,
        ];
        let observed = Estimate {
            service_ms: (t.total_ms - t.embed_queue_ms - t.rerank_queue_ms - t.verify_queue_ms)
                .max(0.0),
            bottleneck_ms: compute.into_iter().fold(0.0, f64::max),
        };
        let mut estimate = self.estimate.lock().unwrap_or_else(|e| e.into_inner());
        *estimate = Some(match *estimate {
            None => observed,
            Some(e) => Estimate {
                service_ms: e.service_ms + SMOOTHING * (observed.service_ms - e.service_ms),
                bottleneck_ms: e.bottleneck_ms
                    + SMOOTHING * (observed.bottleneck_ms - e.bottleneck_ms),
            },
        });
    }

    pub fn estimate(&self) -> Option<Estimate> {
        *self.estimate.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn predicted_ms(&self, in_flight: u64) -> Option<f64> {
        self.estimate()
            .map(|e| e.service_ms + in_flight as f64 * e.bottleneck_ms)
    }

    pub fn admit(&self, in_flight: u64) -> Result<(), u64> {
        if self.budget_ms <= 0.0 {
            return Ok(());
        }
        match self.estimate() {
            Some(e)
                if in_flight > 0
                    && e.service_ms + in_flight as f64 * e.bottleneck_ms > self.budget_ms =>
            {
                Err(((in_flight as f64 * e.bottleneck_ms) / 1000.0)
                    .ceil()
                    .max(1.0) as u64)
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timings(total: f64, verify: f64, verify_queue: f64) -> StageTimings {
        StageTimings {
            embed_ms: 20.0,
            embed_queue_ms: 5.0,
            rerank_ms: 100.0,
            verify_ms: verify,
            verify_queue_ms: verify_queue,
            total_ms: total,
            ..StageTimings::default()
        }
    }

    #[test]
    fn admits_everything_before_the_first_observation() {
        assert_eq!(Admission::new(100).admit(1_000), Ok(()));
    }

    #[test]
    fn bottleneck_is_the_slowest_stage_without_its_queue() {
        let a = Admission::new(0);
        a.record(&timings(1_000.0, 500.0, 200.0));
        let e = a.estimate().unwrap();
        assert_eq!(e.bottleneck_ms, 300.0);
        assert_eq!(e.service_ms, 795.0);
    }

    #[test]
    fn refuses_when_the_queue_would_exceed_the_budget() {
        let a = Admission::new(2_000);
        a.record(&timings(500.0, 400.0, 0.0));
        assert_eq!(a.admit(3), Ok(()));
        assert_eq!(a.admit(4), Err(2));
        assert_eq!(a.predicted_ms(4), Some(2_095.0));
    }

    #[test]
    fn an_idle_server_admits_even_when_one_request_exceeds_the_budget() {
        let a = Admission::new(1_000);
        a.record(&timings(1_500.0, 100.0, 0.0));
        assert_eq!(a.admit(0), Ok(()));
        assert_eq!(a.admit(1), Err(1));
    }

    #[test]
    fn a_zero_budget_turns_admission_off() {
        let a = Admission::new(0);
        a.record(&timings(10_000.0, 9_000.0, 0.0));
        assert_eq!(a.admit(100), Ok(()));
    }

    #[test]
    fn estimate_moves_toward_new_observations() {
        let a = Admission::new(0);
        a.record(&timings(500.0, 400.0, 0.0));
        a.record(&timings(1_500.0, 1_400.0, 0.0));
        let e = a.estimate().unwrap();
        assert!((e.bottleneck_ms - 600.0).abs() < 1e-9);
    }
}
