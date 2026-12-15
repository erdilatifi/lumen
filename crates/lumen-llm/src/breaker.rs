use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakerState {
    Closed,
    Open,
    HalfOpen,
}

struct Inner {
    failures: u32,
    opened_at: Option<Instant>,
    trial: Option<Instant>,
}

pub struct Breaker {
    threshold: u32,
    cooldown: Duration,
    inner: Mutex<Inner>,
}

impl Breaker {
    pub fn new(threshold: u32, cooldown: Duration) -> Self {
        Self {
            threshold,
            cooldown,
            inner: Mutex::new(Inner {
                failures: 0,
                opened_at: None,
                trial: None,
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn state(&self) -> BreakerState {
        let inner = self.lock();
        match inner.opened_at {
            None => BreakerState::Closed,
            Some(t) if t.elapsed() >= self.cooldown => BreakerState::HalfOpen,
            Some(_) => BreakerState::Open,
        }
    }

    pub fn allow(&self) -> bool {
        let mut inner = self.lock();
        match inner.opened_at {
            None => true,
            Some(t)
                if t.elapsed() >= self.cooldown
                    && inner.trial.is_none_or(|t| t.elapsed() >= self.cooldown) =>
            {
                inner.trial = Some(Instant::now());
                true
            }
            Some(_) => false,
        }
    }

    pub fn success(&self) {
        let mut inner = self.lock();
        inner.failures = 0;
        inner.opened_at = None;
        inner.trial = None;
    }

    pub fn failure(&self) {
        let mut inner = self.lock();
        inner.failures += 1;
        if inner.trial.is_some() || inner.failures >= self.threshold {
            inner.opened_at = Some(Instant::now());
            inner.trial = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trial_that_never_reports_does_not_hold_the_circuit_open() {
        let b = Breaker::new(1, Duration::from_millis(200));
        b.failure();
        std::thread::sleep(Duration::from_millis(250));
        assert!(b.allow());
        assert!(!b.allow());
        std::thread::sleep(Duration::from_millis(250));
        assert!(b.allow());
    }

    #[test]
    fn opens_after_threshold_and_half_opens_after_cooldown() {
        let b = Breaker::new(2, Duration::from_millis(200));
        assert!(b.allow());
        b.failure();
        assert_eq!(b.state(), BreakerState::Closed);
        b.failure();
        assert_eq!(b.state(), BreakerState::Open);
        assert!(!b.allow());
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(b.state(), BreakerState::HalfOpen);
        assert!(b.allow());
        assert!(!b.allow());
        b.failure();
        assert_eq!(b.state(), BreakerState::Open);
        std::thread::sleep(Duration::from_millis(250));
        assert!(b.allow());
        b.success();
        assert_eq!(b.state(), BreakerState::Closed);
    }
}
