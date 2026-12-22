use std::future::Future;
use std::path::Path;
use std::time::{Duration, Instant};

use lumen_core::traits::Verifier;
use lumen_core::{Error, Result};
use lumen_models::{BackendRecord, BaseId, Profile};
use lumen_store::Store;
use serde_json::Value;

use crate::promote::GATE_REPORT;

const CHECKER_LATENCY_SHARE: u64 = 10;
const BASE_WEIGHTS: &str = "model.safetensors";
const PROBE_PAIRS: [(&str, &str); 8] = [
    (
        "The cache is flushed when the server stops.",
        "The server flushes its cache on shutdown.",
    ),
    (
        "Keys expire after sixty seconds unless renewed.",
        "Keys never expire.",
    ),
    (
        "Backups run every night at two in the morning.",
        "Backups run nightly.",
    ),
    (
        "Logs are kept for thirty days.",
        "Logs are kept for a month.",
    ),
    (
        "A token bucket limits each key to ten requests per second.",
        "There is no rate limit.",
    ),
    (
        "The index is rebuilt after a schema change.",
        "A schema change rebuilds the index.",
    ),
    (
        "Only one writer may hold the lock at a time.",
        "Many writers can hold the lock.",
    ),
    (
        "The default port is 6333 for the vector store.",
        "The vector store listens on port 6333.",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    BaseMissing,
    Memory,
    Latency,
    Gate,
}

impl Refusal {
    pub fn code(self) -> &'static str {
        match self {
            Refusal::BaseMissing => "base_missing",
            Refusal::Memory => "memory",
            Refusal::Latency => "latency",
            Refusal::Gate => "gate",
        }
    }
}

pub fn needs_check(record: &BackendRecord) -> bool {
    record.base_id.as_deref().is_some_and(|id| id != "xsmall")
        || record
            .min_serving_class
            .as_deref()
            .is_some_and(|class| class != "lite")
}

pub fn probe(verifier: &dyn Verifier) -> Option<Duration> {
    let mut times = Vec::with_capacity(PROBE_PAIRS.len());
    for (premise, claim) in PROBE_PAIRS {
        let started = Instant::now();
        verifier.entailment(claim, &[premise.to_string()]).ok()?;
        times.push(started.elapsed());
    }
    p95(&mut times)
}

fn p95(times: &mut [Duration]) -> Option<Duration> {
    times.sort_unstable();
    let rank = (times.len() * 95).div_ceil(100).checked_sub(1)?;
    times.get(rank).copied()
}

pub struct Check<'a> {
    pub record: &'a BackendRecord,
    pub backend: &'a str,
    pub dir: &'a Path,
    pub models_dir: &'a Path,
    pub profile: Profile,
    pub latency_budget_ms: u64,
    pub floor_report: Option<&'a Value>,
}

impl Check<'_> {
    pub async fn run(
        &self,
        probe: impl Future<Output = Option<Duration>>,
    ) -> std::result::Result<(), Refusal> {
        if !self.base_present() {
            return Err(Refusal::BaseMissing);
        }
        if self
            .record
            .resident_mb
            .is_none_or(|mb| mb > self.profile.serving_budget_mb())
        {
            return Err(Refusal::Memory);
        }
        let allowed = Duration::from_millis(self.latency_budget_ms / CHECKER_LATENCY_SHARE);
        if probe.await.is_none_or(|p95| p95 > allowed) {
            return Err(Refusal::Latency);
        }
        if !self.own_gates_passed() {
            return Err(Refusal::Gate);
        }
        Ok(())
    }

    fn base_present(&self) -> bool {
        match self.record.base_id.as_deref() {
            None | Some("xsmall") => true,
            Some(id) => BaseId::parse(id).is_some_and(|base| {
                self.models_dir
                    .join("bases")
                    .join(base.name())
                    .join(BASE_WEIGHTS)
                    .is_file()
            }),
        }
    }

    fn own_gates_passed(&self) -> bool {
        let Some(report) = self.floor_report else {
            return false;
        };
        let shipped = std::fs::read_to_string(self.dir.join(GATE_REPORT))
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        report["passed"].as_bool() == Some(true)
            && report["candidate_name"].as_str() == Some(self.backend)
            && report["onnx_sha256"].as_str() == Some(self.record.onnx_sha256.as_str())
            && shipped.as_ref() != Some(report)
    }
}

pub struct Admission<'a> {
    pub backend: &'a str,
    pub models_dir: &'a Path,
    pub profile: Profile,
    pub latency_budget_ms: u64,
    pub floor_report: Option<&'a Value>,
}

pub async fn admit_shadow(
    store: &Store,
    admission: &Admission<'_>,
    probe: impl Future<Output = Option<Duration>>,
    now: i64,
) -> Result<String> {
    let backend = admission.backend;
    let dir = lumen_models::backend_dir(backend, admission.models_dir)
        .ok_or_else(|| Error::Invalid(format!("no backend directory for {backend}")))?;
    let record = BackendRecord::load(&dir)?;
    let found = lumen_models::weights_sha256(backend, admission.models_dir).await?;
    if found.as_deref() != Some(record.onnx_sha256.as_str()) {
        return Err(Error::Invalid(format!(
            "{backend}: model.onnx does not match the onnx_sha256 of its backend.json"
        )));
    }
    if needs_check(&record) {
        let check = Check {
            record: &record,
            backend,
            dir: &dir,
            models_dir: admission.models_dir,
            profile: admission.profile,
            latency_budget_ms: admission.latency_budget_ms,
            floor_report: admission.floor_report,
        };
        check.run(probe).await.map_err(|refusal| {
            Error::Invalid(format!("{backend}: serving refused: {}", refusal.code()))
        })?;
    }
    let base = format!("{}@{}", record.source, record.revision);
    store.set_shadow(
        backend,
        &record.onnx_sha256,
        &base,
        record.trained_on()?,
        now,
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::config::ServerConfig;
    use crate::engine::{Engine, SHIPPED_CHECKER};
    use serde_json::json;

    fn write_backend(dir: &Path, base_id: &str, resident_mb: u64) -> String {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("model.onnx"), b"weights").unwrap();
        let sha = lumen_models::sha256_file(&dir.join("model.onnx")).unwrap();
        let record = json!({
            "name": "cand", "input": "pair", "template": null, "output": "sequence",
            "supported_index": 1, "max_tokens": 512,
            "thresholds": {"supported": 0.5, "partial": 0.2}, "margin": 0.36,
            "licence": "Apache-2.0", "source": "https://huggingface.co/x/y", "revision": "0",
            "onnx_sha256": sha, "base_id": base_id, "min_serving_class": "workstation",
            "resident_mb": resident_mb,
        });
        std::fs::write(dir.join("backend.json"), record.to_string()).unwrap();
        sha
    }

    struct Deployment {
        engine: std::sync::Arc<Engine>,
        models: PathBuf,
        _data: tempfile::TempDir,
    }

    fn deployment() -> Deployment {
        let data = tempfile::tempdir().unwrap();
        let models = data.path().join("models");
        let config = ServerConfig {
            data_dir: data.path().to_path_buf(),
            configs_dir: data.path().join("configs"),
            models_dir: models.clone(),
            web_dir: None,
            pipeline: Default::default(),
            providers: Vec::new(),
            vector_backend: "flat".into(),
            qdrant_url: None,
            require_auth: false,
            rate_per_minute: 6_000,
            latency_budget_ms: 20_000,
            no_llm: true,
            verify_open: false,
            verify_limits: lumen_verify::Limits::default(),
            glossary: Default::default(),
            sampling: Default::default(),
            capture_verify: true,
            retention_days: 90,
            review: Default::default(),
            consolidation: Default::default(),
        };
        Deployment {
            engine: Engine::new(config).unwrap(),
            models,
            _data: data,
        }
    }

    async fn attempt(
        d: &Deployment,
        profile: Profile,
        report: Option<&Value>,
        latency: Duration,
    ) -> Result<String> {
        admit_shadow(
            &d.engine.store,
            &Admission {
                backend: "cand",
                models_dir: &d.models,
                profile,
                latency_budget_ms: 20_000,
                floor_report: report,
            },
            async move { Some(latency) },
            1,
        )
        .await
    }

    async fn served(d: &Deployment) -> (String, bool) {
        (
            d.engine.served_verifier(SHIPPED_CHECKER).await,
            d.engine.store.shadow_target().unwrap().is_some(),
        )
    }

    async fn refused(d: &Deployment, result: Result<String>, code: &str) {
        let message = result.unwrap_err().to_string();
        assert!(message.contains(code), "{message}");
        assert_eq!(served(d).await, (SHIPPED_CHECKER.to_string(), false));
    }

    #[tokio::test]
    async fn test_serving_refusals() {
        let d = deployment();
        let dir = d.models.join("backends").join("cand");
        let sha = write_backend(&dir, "base", 5_000);
        let before = served(&d).await;
        assert_eq!(before, (SHIPPED_CHECKER.to_string(), false));
        let report = json!({ "passed": true, "candidate_name": "cand", "onnx_sha256": sha });
        let (fast, slow) = (Duration::from_millis(5), Duration::from_secs(10));
        let lite = Profile::Lite;
        refused(
            &d,
            attempt(&d, lite, Some(&report), fast).await,
            "base_missing",
        )
        .await;
        let base = d.models.join("bases").join("base");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join(BASE_WEIGHTS), b"base").unwrap();
        refused(&d, attempt(&d, lite, Some(&report), fast).await, "memory").await;
        write_backend(&dir, "base", 500);
        refused(&d, attempt(&d, lite, Some(&report), slow).await, "latency").await;
        refused(&d, attempt(&d, lite, None, fast).await, "gate").await;
        std::fs::write(dir.join(GATE_REPORT), report.to_string()).unwrap();
        refused(&d, attempt(&d, lite, Some(&report), fast).await, "gate").await;
        std::fs::remove_file(dir.join(GATE_REPORT)).unwrap();
        std::fs::write(dir.join("model.onnx"), b"tampered").unwrap();
        refused(
            &d,
            attempt(&d, lite, Some(&report), fast).await,
            "onnx_sha256",
        )
        .await;
        write_backend(&dir, "base", 3_000);
        refused(&d, attempt(&d, lite, Some(&report), fast).await, "memory").await;
        attempt(&d, Profile::Workstation, Some(&report), fast)
            .await
            .unwrap();
        assert_eq!(served(&d).await, (SHIPPED_CHECKER.to_string(), true));
    }

    #[tokio::test]
    async fn a_trained_adapter_is_admitted_only_with_the_data_it_was_trained_on() {
        let d = deployment();
        let dir = d.models.join("backends").join("cand");
        write_backend(&dir, "xsmall", 500);
        let path = dir.join("backend.json");
        let mut record: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        record["min_serving_class"] = json!("lite");
        for (adapter, why) in [
            (json!({}), "does not name the data"),
            (json!({ "data_sha256": "unknown" }), "not exported"),
        ] {
            record["adapter"] = adapter;
            std::fs::write(&path, record.to_string()).unwrap();
            let fast = Duration::from_millis(5);
            refused(&d, attempt(&d, Profile::Lite, None, fast).await, why).await;
        }
    }

    #[test]
    fn an_artefact_of_today_needs_no_serving_check() {
        let mut record = BackendRecord::parse(
            &json!({
                "name": "a", "input": "pair", "output": "sequence", "supported_index": 1,
                "max_tokens": 512, "thresholds": {"supported": 0.5, "partial": 0.2},
                "margin": 0.36, "licence": "MIT", "source": "s", "revision": "r",
                "onnx_sha256": "00"
            })
            .to_string(),
        )
        .unwrap();
        assert!(!needs_check(&record));
        record.base_id = Some("xsmall".into());
        record.min_serving_class = Some("lite".into());
        assert!(!needs_check(&record));
        record.base_id = Some("small".into());
        assert!(needs_check(&record));
        record.base_id = None;
        record.min_serving_class = Some("server".into());
        assert!(needs_check(&record));
    }

    #[test]
    fn p95_takes_the_slow_tail() {
        let mut times: Vec<Duration> = (1..=20).map(Duration::from_millis).collect();
        assert_eq!(p95(&mut times), Some(Duration::from_millis(19)));
        assert_eq!(p95(&mut []), None);
    }
}
