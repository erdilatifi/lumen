use std::fmt;
use std::str::FromStr;

use lumen_verify::Report;
use lumen_verify::format::{CertificateInfo, MonitorInfo, VerdictName};

use crate::binding::Binding;
use crate::error::CertifyError;
use crate::issue::{CertificateFile, CertifiedVerdict};
use crate::monitor::{Monitor, MonitorState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnAlarm {
    #[default]
    Abstain,
    Exact,
    Annotate,
}

impl OnAlarm {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Abstain => "abstain",
            Self::Exact => "exact",
            Self::Annotate => "annotate",
        }
    }

    fn notice(&self, monitor: &Monitor) -> String {
        let at = monitor.alarm.as_ref().map_or(String::new(), |a| {
            format!(" at label {} on {}", a.label, a.at)
        });
        let effect = match self {
            Self::Abstain => "certified release is withheld",
            Self::Exact => "released by verbatim quote only, outside the certificate",
            Self::Annotate => "released as certified although the monitor has alarmed",
        };
        format!("monitor alarm{at}: {effect}; issue a new certificate")
    }
}

impl fmt::Display for OnAlarm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for OnAlarm {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "abstain" => Ok(Self::Abstain),
            "exact" => Ok(Self::Exact),
            "annotate" => Ok(Self::Annotate),
            other => Err(format!(
                "unknown --on-alarm '{other}', expected abstain, exact or annotate"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Watch {
    pub monitor: Monitor,
    pub on_alarm: OnAlarm,
}

impl Watch {
    pub fn new(
        monitor: Monitor,
        certificate: &CertificateFile,
        on_alarm: OnAlarm,
    ) -> Result<Self, CertifyError> {
        monitor.bind(certificate)?;
        Ok(Self { monitor, on_alarm })
    }

    pub fn alarmed(&self, now_ms: i64) -> Option<OnAlarm> {
        (self.monitor.state(now_ms) == MonitorState::Alarm).then_some(self.on_alarm)
    }

    fn info(&self, now_ms: i64) -> MonitorInfo {
        let alarmed = self.alarmed(now_ms);
        MonitorInfo {
            state: self.monitor.state(now_ms).name().to_string(),
            labels: self.monitor.labels,
            e_value: self.monitor.e_value(),
            action: alarmed.map(|a| a.name().to_string()),
            notice: alarmed.map(|a| a.notice(&self.monitor)),
        }
    }
}

fn unmonitored() -> MonitorInfo {
    MonitorInfo {
        state: MonitorState::Unmonitored(crate::monitor::Unmonitored::NoMonitor)
            .name()
            .to_string(),
        labels: 0,
        e_value: 1.0,
        action: None,
        notice: None,
    }
}

pub fn release_exact(report: &mut Report, exact: &Report) {
    report.verified_text = supported_text(exact, |_| true);
    if let Some(certificate) = report.certificate.as_mut() {
        certificate.released = false;
    }
}

fn supported_text(
    report: &Report,
    released: impl Fn(&lumen_verify::format::SentenceReport) -> bool,
) -> String {
    report
        .sentences
        .iter()
        .filter(|s| s.verdict == VerdictName::Supported && released(s))
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone)]
pub struct Enforcer {
    certificate: CertificateFile,
    threshold: f64,
}

impl Enforcer {
    pub fn new(certificate: CertificateFile, running: &Binding) -> Result<Self, CertifyError> {
        let mut bound = certificate.binding.clone();
        if let Err(fields) = bound.absorb(running) {
            return Err(CertifyError::Refused {
                certificate: certificate.binding_sha256.clone(),
                running: running.sha256(),
                fields: fields.join(", "),
            });
        }
        match certificate.verdict {
            CertifiedVerdict::Certified { threshold, .. } => Ok(Self {
                certificate,
                threshold,
            }),
            CertifiedVerdict::NotCertifiable { certifiable_alpha } => {
                Err(CertifyError::NotCertifiable(not_certifiable(
                    certificate.preset.alpha,
                    certifiable_alpha,
                )))
            }
        }
    }

    pub fn certificate(&self) -> &CertificateFile {
        &self.certificate
    }

    pub fn check_assurance(&self, assurance: Option<&str>) -> Result<(), CertifyError> {
        let bound = self.certificate.binding.assurance.as_deref();
        let assurance = assurance.filter(|a| *a != "standard");
        if assurance == bound {
            return Ok(());
        }
        Err(CertifyError::Stale {
            bound: bound.unwrap_or("default").to_string(),
            requested: assurance.unwrap_or("default").to_string(),
        })
    }

    pub fn apply(
        &self,
        report: &mut Report,
        watch: Option<&Watch>,
        now_ms: i64,
    ) -> Result<Option<OnAlarm>, CertifyError> {
        self.check_assurance(report.verifier.assurance.as_deref())?;
        let released = |s: &lumen_verify::format::SentenceReport| {
            s.support().is_some_and(|v| v >= self.threshold)
        };
        let alarmed = watch.and_then(|w| w.alarmed(now_ms));
        let withheld = matches!(alarmed, Some(OnAlarm::Abstain | OnAlarm::Exact));
        report.verified_text = if withheld {
            String::new()
        } else {
            supported_text(report, released)
        };
        report.certificate = Some(CertificateInfo {
            sha256: self.certificate.certificate_sha256.clone(),
            preset: self.certificate.preset.name.clone(),
            alpha: self.certificate.preset.alpha,
            delta: self.certificate.preset.delta,
            threshold: self.threshold,
            released: !withheld && report.sentences.iter().any(released),
            monitor: Some(watch.map_or_else(unmonitored, |w| w.info(now_ms))),
        });
        Ok(alarmed)
    }
}

pub fn not_certifiable(alpha: f64, certifiable_alpha: Option<f64>) -> String {
    match certifiable_alpha {
        Some(certifiable) => format!(
            "not certifiable at α = {alpha}; the same data certifies α = {}",
            round(certifiable)
        ),
        None => {
            format!("not certifiable at α = {alpha}; no α ≤ 0.5 is certifiable on the same data")
        }
    }
}

fn round(value: f64) -> f64 {
    (value * 1000.0).ceil() / 1000.0
}
