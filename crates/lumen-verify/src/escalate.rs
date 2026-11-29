use std::sync::{Arc, OnceLock};

use lumen_core::traits::Verifier;

use crate::request::VerifyError;

pub type Loaded = (Arc<dyn Verifier>, Option<String>);

pub trait LazyVerifier: Send + Sync {
    fn id(&self) -> &str;
    fn get(&self) -> Result<Loaded, VerifyError>;
}

pub struct Lazy<F> {
    id: String,
    load: F,
    cell: OnceLock<Result<Loaded, VerifyError>>,
}

impl<F> Lazy<F>
where
    F: Fn() -> Result<Loaded, VerifyError> + Send + Sync,
{
    pub fn new(id: impl Into<String>, load: F) -> Self {
        Self {
            id: id.into(),
            load,
            cell: OnceLock::new(),
        }
    }
}

impl<F> LazyVerifier for Lazy<F>
where
    F: Fn() -> Result<Loaded, VerifyError> + Send + Sync,
{
    fn id(&self) -> &str {
        &self.id
    }

    fn get(&self) -> Result<Loaded, VerifyError> {
        self.cell.get_or_init(|| (self.load)()).clone()
    }
}

pub struct Escalation {
    pub verifier: Arc<dyn LazyVerifier>,
    pub low: f32,
    pub high: f32,
}

impl Escalation {
    pub fn routes(&self, score: f64) -> bool {
        bound(self.low) <= score && score < bound(self.high)
    }
}

pub fn bound(value: f32) -> f64 {
    (f64::from(value) * 10_000.0).round() / 10_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Never;

    impl LazyVerifier for Never {
        fn id(&self) -> &str {
            "never"
        }

        fn get(&self) -> Result<(Arc<dyn Verifier>, Option<String>), VerifyError> {
            Err(VerifyError::Unavailable("never".into()))
        }
    }

    #[test]
    fn band_is_half_open_on_rounded_bounds() {
        let e = Escalation {
            verifier: Arc::new(Never),
            low: 0.3,
            high: 0.9,
        };
        assert!(e.routes(0.3));
        assert!(e.routes(0.8999));
        assert!(!e.routes(0.9));
        assert!(!e.routes(0.2999));
    }
}
