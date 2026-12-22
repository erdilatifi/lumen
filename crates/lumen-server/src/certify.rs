use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use lumen_certify::{
    Binding, CertificateFile, CertifyError, Enforcer, Monitor, OnAlarm, RECORD_FORMAT, RecordLine,
    RunDir, Watch, rfc3339,
};
use lumen_core::types::LlmPolicy;
use lumen_verify::{Checker, Report, Request};
use thiserror::Error;

use crate::api::verify::escalation;
use crate::engine::Engine;

#[derive(Debug, Default)]
pub struct Mount {
    pub certificate: Option<PathBuf>,
    pub monitor: Option<PathBuf>,
    pub on_alarm: Option<OnAlarm>,
    pub run: Option<PathBuf>,
    pub record: Option<PathBuf>,
}

#[derive(Debug, Error)]
pub enum MountError {
    #[error(transparent)]
    Certify(#[from] CertifyError),
    #[error("verifier '{0}' cannot load: {1}")]
    Verifier(String, String),
    #[error("{path}: {source}")]
    Record { path: PathBuf, source: io::Error },
}

#[derive(Default)]
pub struct Certification {
    pub enforcer: Option<Enforcer>,
    pub monitor: Option<Monitored>,
    pub run: Option<RunDir>,
    record: Option<Mutex<File>>,
}

pub struct Monitored {
    path: PathBuf,
    certificate: CertificateFile,
    loaded: Mutex<(Option<SystemTime>, Watch)>,
}

impl Monitored {
    pub fn open(
        path: PathBuf,
        certificate: &CertificateFile,
        on_alarm: OnAlarm,
    ) -> Result<Self, CertifyError> {
        let modified = modified(&path);
        let watch = Watch::new(Monitor::load(&path)?, certificate, on_alarm)?;
        Ok(Self {
            path,
            certificate: certificate.clone(),
            loaded: Mutex::new((modified, watch)),
        })
    }

    pub fn watch(&self) -> Result<Watch, CertifyError> {
        let mut loaded = self
            .loaded
            .lock()
            .map_err(|_| CertifyError::Monitor("monitor state poisoned".into()))?;
        let modified = modified(&self.path);
        if modified != loaded.0 {
            let watch = Watch::new(
                Monitor::load(&self.path)?,
                &self.certificate,
                loaded.1.on_alarm,
            )?;
            *loaded = (modified, watch);
        }
        Ok(loaded.1.clone())
    }
}

fn modified(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl Certification {
    pub fn monitor_gauges(&self, now_ms: i64) -> Vec<(String, f64)> {
        if self.enforcer.is_none() {
            return Vec::new();
        }
        let Some(monitored) = &self.monitor else {
            return vec![("monitor_state".into(), 0.0)];
        };
        let Ok(watch) = monitored.watch() else {
            return vec![("monitor_state".into(), 0.0)];
        };
        let m = &watch.monitor;
        vec![
            ("monitor_state".into(), f64::from(m.state(now_ms).gauge())),
            ("monitor_labels".into(), m.labels as f64),
            ("monitor_flagged".into(), m.flagged as f64),
            ("monitor_e_value".into(), m.e_value()),
            ("monitor_alarm_e_value".into(), m.alarm_e_value()),
            ("monitor_null_mean".into(), m.null_mean),
            ("monitor_window".into(), m.window as f64),
            ("monitor_label_rate".into(), m.label_rate),
        ]
    }

    pub fn record(&self, request: &Request, report: &Report) -> io::Result<()> {
        let Some(file) = &self.record else {
            return Ok(());
        };
        let line = RecordLine {
            format: RECORD_FORMAT.to_string(),
            id: uuid::Uuid::new_v4().to_string(),
            at: rfc3339(lumen_core::now_ms()),
            request: request.clone(),
            report: report.clone(),
        };
        let mut text = serde_json::to_string(&line)?;
        text.push('\n');
        let mut file = file
            .lock()
            .map_err(|_| io::Error::other("record log poisoned"))?;
        file.write_all(text.as_bytes())?;
        file.flush()
    }
}

pub async fn mount(engine: &Arc<Engine>, mount: Mount) -> Result<(), MountError> {
    let enforcer = match &mount.certificate {
        Some(path) => Some(enforcer(engine, CertificateFile::load(path)?).await?),
        None => None,
    };
    let monitor = match (&enforcer, mount.monitor) {
        (Some(enforcer), Some(path)) => Some(Monitored::open(
            path,
            enforcer.certificate(),
            mount.on_alarm.unwrap_or_default(),
        )?),
        _ => None,
    };
    let run = match &mount.run {
        Some(path) => {
            let run = RunDir::new(path);
            run.items()?;
            Some(run)
        }
        None => None,
    };
    let record = match &mount.record {
        Some(path) => Some(Mutex::new(
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map_err(|source| MountError::Record {
                    path: path.clone(),
                    source,
                })?,
        )),
        None => None,
    };
    let _ = engine.certification.set(Certification {
        enforcer,
        monitor,
        run,
        record,
    });
    Ok(())
}

async fn enforcer(engine: &Arc<Engine>, file: CertificateFile) -> Result<Enforcer, MountError> {
    let config = &engine.config;
    let id = config.pipeline.verify.model.clone();
    let (verifier, sha256) = engine
        .strict_verifier(&id, LlmPolicy::RemoteAllowed)
        .await
        .map_err(|e| MountError::Verifier(id.clone(), e.to_string()))?;
    let mut checker = Checker::new(verifier, sha256);
    checker.glossary = config.glossary.clone();
    let cascade = config.pipeline.verify.cascade.clone().unwrap_or_default();
    let escalation_sha256 = lumen_models::weights_sha256(&cascade.model, &config.models_dir)
        .await
        .ok()
        .flatten();
    checker.escalation = Some(escalation(engine));
    let running = Binding::of(&checker.info(file.binding.assurance.as_deref(), escalation_sha256));
    Ok(Enforcer::new(file, &running)?)
}
