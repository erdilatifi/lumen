use std::collections::HashSet;
use std::path::Path;

use lumen_stats::{DETECTION, Design, FixedBet};
use serde::{Deserialize, Serialize};

use crate::error::CertifyError;
use crate::issue::{CertificateFile, Labelled};
use crate::run::{KeyEntry, RunDir, Tier, read_json, rfc3339, write_json};

pub const MONITOR_FORMAT: &str = "lumen-monitor/1";
pub const MONITOR_FILE: &str = "monitor.json";
pub const CERTIFICATE_FILE: &str = "certificate.json";
pub const ALTERNATIVE_FACTOR: f64 = 3.0;
const DAY_MS: f64 = 86_400_000.0;
const WEALTH_TOLERANCE: f64 = 1e-9;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StreamBatch {
    pub run: String,
    pub run_sha256: String,
    pub added_at: String,
    pub added_ms: i64,
    pub outcomes: String,
    pub controls: u64,
    pub missed: u64,
    pub requests: Vec<String>,
}

impl StreamBatch {
    pub fn labels(&self) -> u64 {
        self.outcomes.len() as u64
    }

    pub fn miss_rate(&self) -> Option<f64> {
        (self.controls > 0).then_some(self.missed as f64 / self.controls as f64)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlarmInfo {
    pub label: u64,
    pub at: String,
    pub at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Monitor {
    pub format: String,
    pub certificate_sha256: String,
    pub preset: String,
    pub alpha: f64,
    pub delta: f64,
    pub miss_upper: f64,
    pub threshold: f64,
    pub null_mean: f64,
    pub alternative: f64,
    pub bet: f64,
    pub log_threshold: f64,
    pub false_alarm_bound: f64,
    pub window: u64,
    pub detection: f64,
    pub label_rate: f64,
    pub delay_days: f64,
    pub started_at: String,
    pub started_ms: i64,
    pub batches: Vec<StreamBatch>,
    pub labels: u64,
    pub flagged: u64,
    pub log_wealth: f64,
    pub alarm: Option<AlarmInfo>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unmonitored {
    NoMonitor,
    NoLabels,
    Stale { days: f64, delay_days: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MonitorState {
    Unmonitored(Unmonitored),
    Healthy,
    Alarm,
}

impl MonitorState {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Unmonitored(_) => "unmonitored",
            Self::Healthy => "healthy",
            Self::Alarm => "alarm",
        }
    }

    pub fn gauge(&self) -> u8 {
        match self {
            Self::Unmonitored(_) => 0,
            Self::Healthy => 1,
            Self::Alarm => 2,
        }
    }
}

impl Monitor {
    pub fn init(
        certificate: &CertificateFile,
        label_rate: f64,
        now_ms: i64,
    ) -> Result<Self, CertifyError> {
        let threshold = certificate.threshold().ok_or_else(|| {
            CertifyError::Monitor("the certificate is not certifiable, nothing is released".into())
        })?;
        if !(label_rate > 0.0 && label_rate.is_finite()) {
            return Err(CertifyError::Monitor(format!(
                "--label-rate must be a positive number of labels per day, got {label_rate}"
            )));
        }
        let null_mean = certificate.target;
        let design = Design::new(
            null_mean,
            ALTERNATIVE_FACTOR * null_mean,
            certificate.preset.delta,
        )
        .map_err(|e| {
            CertifyError::Monitor(format!("no monitor design for θ₀ = {null_mean}: {e}"))
        })?;
        let started_at = rfc3339(now_ms);
        Ok(Self {
            format: MONITOR_FORMAT.to_string(),
            certificate_sha256: certificate.certificate_sha256.clone(),
            preset: certificate.preset.name.clone(),
            alpha: certificate.preset.alpha,
            delta: certificate.preset.delta,
            miss_upper: certificate.miss.upper,
            threshold,
            null_mean: design.null_mean,
            alternative: design.alternative,
            bet: design.bet,
            log_threshold: design.log_threshold,
            false_alarm_bound: design.false_alarm,
            window: design.window,
            detection: DETECTION,
            label_rate,
            delay_days: design.window as f64 / label_rate,
            started_at: started_at.clone(),
            started_ms: now_ms,
            batches: Vec::new(),
            labels: 0,
            flagged: 0,
            log_wealth: 0.0,
            alarm: None,
            updated_at: started_at,
        })
    }

    pub fn load(path: &Path) -> Result<Self, CertifyError> {
        let monitor: Self = read_json(path)?;
        if monitor.format != MONITOR_FORMAT {
            return Err(CertifyError::Format {
                expected: MONITOR_FORMAT,
                found: monitor.format,
            });
        }
        let replayed = monitor.replay()?;
        if replayed.labels != monitor.labels
            || replayed.flagged != monitor.flagged
            || (replayed.log_wealth - monitor.log_wealth).abs() > WEALTH_TOLERANCE
            || replayed.alarm != monitor.alarm
        {
            return Err(CertifyError::Monitor(format!(
                "{} does not match the replay of its stored outcomes",
                path.display()
            )));
        }
        Ok(monitor)
    }

    pub fn save(&self, path: &Path) -> Result<(), CertifyError> {
        write_json(path, self)
    }

    pub fn bind(&self, certificate: &CertificateFile) -> Result<(), CertifyError> {
        if self.certificate_sha256 != certificate.certificate_sha256 {
            return Err(CertifyError::MonitorMismatch {
                monitor: self.certificate_sha256.clone(),
                certificate: certificate.certificate_sha256.clone(),
            });
        }
        Ok(())
    }

    pub fn design(&self) -> Design {
        Design {
            null_mean: self.null_mean,
            alternative: self.alternative,
            delta: self.delta,
            bet: self.bet,
            log_threshold: self.log_threshold,
            false_alarm: self.false_alarm_bound,
            window: self.window,
            power: self.detection,
        }
    }

    pub fn alarm_e_value(&self) -> f64 {
        self.log_threshold.exp()
    }

    pub fn e_value(&self) -> f64 {
        self.log_wealth.exp()
    }

    pub fn observed_rate(&self, now_ms: i64) -> f64 {
        let days = (now_ms - self.started_ms) as f64 / DAY_MS;
        if days > 0.0 {
            self.labels as f64 / days
        } else {
            0.0
        }
    }

    pub fn state(&self, now_ms: i64) -> MonitorState {
        if self.alarm.is_some() {
            return MonitorState::Alarm;
        }
        let Some(last) = self.batches.iter().rev().find(|b| b.labels() > 0) else {
            return MonitorState::Unmonitored(Unmonitored::NoLabels);
        };
        let days = (now_ms - last.added_ms) as f64 / DAY_MS;
        if days > self.delay_days {
            return MonitorState::Unmonitored(Unmonitored::Stale {
                days,
                delay_days: self.delay_days,
            });
        }
        MonitorState::Healthy
    }

    pub fn add(
        &mut self,
        certificate_run: &RunDir,
        batch: &RunDir,
        now_ms: i64,
    ) -> Result<&StreamBatch, CertifyError> {
        if now_ms < self.started_ms {
            return Err(CertifyError::Monitor(format!(
                "the clock reads {}, before the monitor started at {}",
                rfc3339(now_ms),
                self.started_at
            )));
        }
        let certificate = CertificateFile::load(&certificate_run.path(CERTIFICATE_FILE))?;
        self.bind(&certificate)?;
        let run = batch.run()?;
        if run.binding_sha256.as_deref() != Some(certificate.binding_sha256.as_str()) {
            return Err(CertifyError::Monitor(
                "the batch was built with a different verifier binding than the certificate".into(),
            ));
        }
        let run_sha256 = batch.run_sha256()?;
        if run_sha256 == certificate_run.run_sha256()? {
            return Err(CertifyError::Monitor(
                "the batch is the certificate's own run".into(),
            ));
        }
        if self.batches.iter().any(|b| b.run_sha256 == run_sha256) {
            return Err(CertifyError::Monitor("the batch was already added".into()));
        }
        let labelled = Labelled::read(batch)?;
        let requests: Vec<String> = labelled.requests().into_iter().map(String::from).collect();
        let mut seen: HashSet<String> = answer_requests(certificate_run)?;
        seen.extend(self.batches.iter().flat_map(|b| b.requests.iter().cloned()));
        if let Some(repeat) = requests.iter().find(|r| seen.contains(*r)) {
            return Err(CertifyError::Monitor(format!(
                "request {repeat} was already used by the certificate or an earlier batch"
            )));
        }
        let (answers, _) = labelled.answers();
        let outcomes: String = answers
            .iter()
            .filter_map(|a| a.outcome(self.threshold))
            .map(|flagged| if flagged { '1' } else { '0' })
            .collect();
        let (controls, missed) = Tier::ALL
            .into_iter()
            .flat_map(|tier| labelled.batch(tier))
            .fold((0, 0), |(c, m), b| (c + b.controls, m + b.missed));
        let added_at = rfc3339(now_ms);
        self.batches.push(StreamBatch {
            run: batch.root().display().to_string(),
            run_sha256,
            added_at: added_at.clone(),
            added_ms: now_ms,
            outcomes,
            controls,
            missed,
            requests,
        });
        let replayed = self.replay()?;
        self.labels = replayed.labels;
        self.flagged = replayed.flagged;
        self.log_wealth = replayed.log_wealth;
        self.alarm = replayed.alarm;
        self.updated_at = added_at;
        Ok(self.batches.last().expect("just pushed"))
    }

    fn replay(&self) -> Result<Replay, CertifyError> {
        let mut bet = FixedBet::new(&self.design());
        let mut alarm = None;
        for batch in &self.batches {
            for outcome in batch.outcomes.chars() {
                let flagged = match outcome {
                    '0' => false,
                    '1' => true,
                    other => {
                        return Err(CertifyError::Monitor(format!(
                            "outcome {other:?} in batch {} is not 0 or 1",
                            batch.run
                        )));
                    }
                };
                if bet.observe(flagged) && alarm.is_none() {
                    alarm = Some(AlarmInfo {
                        label: bet.steps(),
                        at: batch.added_at.clone(),
                        at_ms: batch.added_ms,
                    });
                }
            }
        }
        Ok(Replay {
            labels: bet.steps(),
            flagged: bet.flagged(),
            log_wealth: bet.log_wealth(),
            alarm,
        })
    }
}

struct Replay {
    labels: u64,
    flagged: u64,
    log_wealth: f64,
    alarm: Option<AlarmInfo>,
}

fn answer_requests(dir: &RunDir) -> Result<HashSet<String>, CertifyError> {
    Ok(dir
        .key()?
        .entries
        .into_iter()
        .filter_map(|e| match e {
            KeyEntry::Answer { request, .. } => Some(request),
            KeyEntry::Control { .. } => None,
        })
        .collect())
}
