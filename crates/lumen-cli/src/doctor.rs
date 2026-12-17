use std::path::Path;

use anyhow::Result;
use lumen_models::ProfileSource;
use lumen_server::ServerConfig;
use serde_json::json;

use crate::settings::Settings;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Ok,
    Warn,
    Fail,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Warn => "warn",
            Status::Fail => "fail",
        }
    }
}

pub struct Check {
    name: &'static str,
    status: Status,
    detail: String,
    fix: Option<String>,
}

fn check(name: &'static str, status: Status, detail: String, fix: Option<String>) -> Check {
    Check {
        name,
        status,
        detail,
        fix,
    }
}

const MEMORY_FLOOR_MB: u64 = 1024;

pub fn config(settings: &Result<Settings>) -> Check {
    match settings {
        Ok(s) => {
            let detail = s.file.as_ref().map_or("no lumen.toml".into(), |p| {
                format!("{} parses", p.display())
            });
            check("config", Status::Ok, detail, None)
        }
        Err(e) => check(
            "config",
            Status::Fail,
            format!("{e:#}"),
            Some(
                "fix the line named above, or run `lumen init --preset lite` for a fresh file"
                    .into(),
            ),
        ),
    }
}

fn profile() -> Check {
    let system = lumen_models::system();
    let hardware = &system.hardware;
    let ram = hardware
        .total_ram_mb
        .map_or("unknown RAM".into(), |mb| format!("{mb} MB RAM"));
    let source = match system.source {
        ProfileSource::Auto => "auto",
        ProfileSource::Config => "lumen.toml or .env",
        ProfileSource::Env => "env",
        ProfileSource::Flag => "flag",
    };
    let detail = format!(
        "{} ({source}), {ram}, {} cores, accelerator {}, effective class {}",
        system.profile.name(),
        hardware.logical_cores,
        crate::tier::accelerator_label(system),
        system.effective_class().name()
    );
    check("profile", Status::Ok, detail, None)
}

fn data_dir(dir: &Path) -> Check {
    let probe = dir.join(".doctor-probe");
    let writable = std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&probe, b"ok"))
        .and_then(|()| std::fs::remove_file(&probe));
    match writable {
        Ok(()) => check(
            "data_dir",
            Status::Ok,
            format!("{} is writable", dir.display()),
            None,
        ),
        Err(e) => check(
            "data_dir",
            Status::Fail,
            format!("{}: {e}", dir.display()),
            Some("set data_dir in lumen.toml or --data-dir to a writable folder".into()),
        ),
    }
}

fn model(name: &'static str, id: &str, root: &Path, missing: Status) -> Check {
    match lumen_models::verifier_weights(id, root) {
        Ok(_) => check(
            name,
            Status::Ok,
            format!("{id} in {}", root.display()),
            None,
        ),
        Err(e) => check(
            name,
            missing,
            e.to_string(),
            Some(format!("lumen pull {id}")),
        ),
    }
}

fn memory() -> Check {
    match lumen_models::system().hardware.available_ram_mb {
        Some(mb) if mb < MEMORY_FLOOR_MB => check(
            "memory",
            Status::Warn,
            format!("{mb} MB available; the verifier needs about {MEMORY_FLOOR_MB} MB"),
            Some("close other programs before verifying".into()),
        ),
        Some(mb) => check("memory", Status::Ok, format!("{mb} MB available"), None),
        None => check("memory", Status::Warn, "available RAM unknown".into(), None),
    }
}

fn proxy() -> Check {
    let read = |name: &str| std::env::var(name).ok().map(|v| v.trim().to_string());
    match (read("LUMEN_UPSTREAM_API_KEY"), read("LUMEN_PROXY_TOKEN")) {
        (Some(key), Some(token)) if !key.is_empty() && key == token => check(
            "proxy",
            Status::Fail,
            "LUMEN_UPSTREAM_API_KEY equals LUMEN_PROXY_TOKEN; the proxy refuses to start".into(),
            Some("give clients a separate token: unset LUMEN_PROXY_TOKEN and run `lumen proxy token`".into()),
        ),
        (key, _) => {
            let state = if key.is_some_and(|k| !k.is_empty()) { "set" } else { "unset" };
            check("proxy", Status::Ok, format!("upstream key {state}"), None)
        }
    }
}

pub fn run(first: Check, config: Option<&ServerConfig>, as_json: bool) -> Result<u8> {
    let mut checks = vec![first, profile()];
    if let Some(config) = config {
        let cascade = config.pipeline.verify.cascade.clone().unwrap_or_default();
        checks.push(data_dir(&config.data_dir));
        checks.push(model(
            "verifier",
            &config.pipeline.verify.model,
            &config.models_dir,
            Status::Fail,
        ));
        checks.push(model(
            "cascade",
            &cascade.model,
            &config.models_dir,
            Status::Warn,
        ));
    }
    checks.push(memory());
    checks.push(proxy());
    let failed = checks.iter().any(|c| c.status == Status::Fail);
    if as_json {
        let rows: Vec<_> = checks
            .iter()
            .map(|c| json!({ "name": c.name, "status": c.status.label(), "detail": c.detail, "fix": c.fix }))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "ok": !failed, "checks": rows }))?
        );
    } else {
        for c in &checks {
            println!("{:<4} {:<9} {}", c.status.label(), c.name, c.detail);
            if let Some(fix) = &c.fix {
                println!("               fix: {fix}");
            }
        }
    }
    Ok(u8::from(failed))
}
