use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use lumen_certify::{
    Binding, CertificateFile, CertifyError, Enforcer, RECORD_FORMAT, RecordLine, RunDir, rfc3339,
};
use lumen_verify::{Checker, Report, Request};
use thiserror::Error;

use crate::api::verify::escalation;
use crate::engine::Engine;

#[derive(Debug, Default)]
pub struct Mount {
    pub certificate: Option<PathBuf>,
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
    pub run: Option<RunDir>,
    record: Option<Mutex<File>>,
}

impl Certification {
    pub fn record(&self, request: Request, report: &Report) -> io::Result<()> {
        let Some(file) = &self.record else {
            return Ok(());
        };
        let line = RecordLine {
            format: RECORD_FORMAT.to_string(),
            id: uuid::Uuid::new_v4().to_string(),
            at: rfc3339(lumen_core::now_ms()),
            request,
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
        run,
        record,
    });
    Ok(())
}

async fn enforcer(engine: &Arc<Engine>, file: CertificateFile) -> Result<Enforcer, MountError> {
    let config = &engine.config;
    let id = config.pipeline.verify.model.clone();
    let (verifier, sha256) = engine
        .strict_verifier(&id)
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
