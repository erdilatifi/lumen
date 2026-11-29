use lumen_verify::Report;
use lumen_verify::format::{CertificateInfo, VerdictName};

use crate::binding::Binding;
use crate::error::CertifyError;
use crate::issue::{CertificateFile, CertifiedVerdict};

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

    pub fn apply(&self, report: &mut Report) -> Result<(), CertifyError> {
        self.check_assurance(report.verifier.assurance.as_deref())?;
        let released = |s: &lumen_verify::format::SentenceReport| {
            s.support().is_some_and(|v| v >= self.threshold)
        };
        report.verified_text = report
            .sentences
            .iter()
            .filter(|s| s.verdict == VerdictName::Supported && released(s))
            .map(|s| s.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        report.certificate = Some(CertificateInfo {
            sha256: self.certificate.certificate_sha256.clone(),
            preset: self.certificate.preset.name.clone(),
            alpha: self.certificate.preset.alpha,
            delta: self.certificate.preset.delta,
            threshold: self.threshold,
            released: report.sentences.iter().any(released),
        });
        Ok(())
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
