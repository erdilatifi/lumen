macro_rules! distribution {
    () => {
        "lumen-verify"
    };
}

pub const DISTRIBUTION: &str = distribution!();
pub const FORMAT: &str = concat!(distribution!(), "/0.1");

pub mod check;
pub mod claims;
pub mod combine;
pub mod contract;
pub mod disagree;
pub mod escalate;
pub mod exact;
pub mod format;
pub mod judge;
pub mod language;
pub mod margin;
pub mod otel;
pub mod provenance;
pub mod recheck;
pub mod repair;
pub mod request;
pub mod typed;

pub use check::{Checker, Escalated, Judged, Outcome};
pub use escalate::{Escalation, Lazy, LazyVerifier, Loaded};
pub use format::{
    CertificateInfo, MonitorInfo, Reason, Report, Request, SentenceReport, VerdictName,
};
pub use request::{Limits, VerifyError};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_the_crate() {
        assert_eq!(DISTRIBUTION, env!("CARGO_PKG_NAME"));
        assert_eq!(FORMAT, "lumen-verify/0.1");
    }
}
