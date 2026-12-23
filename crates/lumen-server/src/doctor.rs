use std::path::Path;

use lumen_models::{ProfileSource, System};

use crate::ServerConfig;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Warn,
    Fail,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Warn => "warn",
            Status::Fail => "fail",
        }
    }
}

pub struct Check {
    pub name: &'static str,
    pub status: Status,
    pub detail: String,
    pub fix: Option<String>,
    pub plain: &'static str,
}

const MEMORY_FLOOR_MB: u64 = 1024;

pub fn accelerator_label(system: &System) -> String {
    match (
        &system.accelerator.vram_mb,
        system.accelerator.name.as_str(),
    ) {
        (Some(mb), name) => format!("{} {name} ({mb} MiB)", system.accelerator.kind.name()),
        (None, _) => system.accelerator.kind.name().to_string(),
    }
}

pub fn machine(config: Option<&ServerConfig>) -> Vec<Check> {
    let mut checks = vec![profile()];
    if let Some(config) = config {
        let cascade = config.pipeline.verify.cascade.clone().unwrap_or_default();
        checks.push(data_dir(&config.data_dir));
        checks.push(verifier(&config.pipeline.verify.model, &config.models_dir));
        checks.push(second_checker(&cascade.model, &config.models_dir));
    }
    checks.push(memory());
    checks.push(proxy());
    checks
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
        accelerator_label(system),
        system.effective_class().name()
    );
    Check {
        name: "profile",
        status: Status::Ok,
        detail,
        fix: None,
        plain: "Lumen has set itself up for this computer.",
    }
}

fn data_dir(dir: &Path) -> Check {
    let probe = dir.join(format!(".doctor-probe-{}", uuid::Uuid::now_v7().simple()));
    let writable = std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&probe, b"ok"))
        .and_then(|()| std::fs::remove_file(&probe));
    match writable {
        Ok(()) => Check {
            name: "data_dir",
            status: Status::Ok,
            detail: format!("{} is writable", dir.display()),
            fix: None,
            plain: "Lumen can save files in its data folder.",
        },
        Err(e) => Check {
            name: "data_dir",
            status: Status::Fail,
            detail: format!("{}: {e}", dir.display()),
            fix: Some("set data_dir in lumen.toml or --data-dir to a writable folder".into()),
            plain: "Lumen cannot save files in its data folder.",
        },
    }
}

fn model(
    name: &'static str,
    id: &str,
    root: &Path,
    missing: Status,
    plain: [&'static str; 2],
) -> Check {
    let [present, absent] = plain;
    match lumen_models::verifier_weights(id, root) {
        Ok(_) => Check {
            name,
            status: Status::Ok,
            detail: format!("{id} in {}", root.display()),
            fix: None,
            plain: present,
        },
        Err(e) => Check {
            name,
            status: missing,
            detail: e.to_string(),
            fix: Some(format!("lumen pull {id}")),
            plain: absent,
        },
    }
}

fn verifier(id: &str, root: &Path) -> Check {
    model(
        "verifier",
        id,
        root,
        Status::Fail,
        [
            "The answer checker is ready.",
            "The answer checker is not downloaded, so answers cannot be checked.",
        ],
    )
}

fn second_checker(id: &str, root: &Path) -> Check {
    model(
        "cascade",
        id,
        root,
        Status::Warn,
        [
            "The optional second checker is ready.",
            "The optional second checker is not downloaded.",
        ],
    )
}

fn memory() -> Check {
    let (status, detail, fix, plain) = match lumen_models::system().hardware.available_ram_mb {
        Some(mb) if mb < MEMORY_FLOOR_MB => (
            Status::Warn,
            format!("{mb} MB available; the verifier needs about {MEMORY_FLOOR_MB} MB"),
            Some("close other programs before verifying".into()),
            "Free memory was low when Lumen started. Close other programs and start Lumen again.",
        ),
        Some(mb) => (
            Status::Ok,
            format!("{mb} MB available"),
            None,
            "There was enough free memory when Lumen started.",
        ),
        None => (
            Status::Warn,
            "available RAM unknown".into(),
            None,
            "Lumen cannot tell how much memory is free.",
        ),
    };
    Check {
        name: "memory",
        status,
        detail,
        fix,
        plain,
    }
}

fn proxy() -> Check {
    let read = |name: &str| std::env::var(name).ok().map(|v| v.trim().to_string());
    match (read("LUMEN_UPSTREAM_API_KEY"), read("LUMEN_PROXY_TOKEN")) {
        (Some(key), Some(token)) if !key.is_empty() && key == token => Check {
            name: "proxy",
            status: Status::Fail,
            detail: "LUMEN_UPSTREAM_API_KEY equals LUMEN_PROXY_TOKEN; the proxy refuses to start".into(),
            fix: Some("give clients a separate token: unset LUMEN_PROXY_TOKEN and run `lumen proxy token`".into()),
            plain: "Two secrets for connecting other apps are the same, so that connection will not start.",
        },
        (key, _) => {
            let state = if key.is_some_and(|k| !k.is_empty()) { "set" } else { "unset" };
            Check {
                name: "proxy",
                status: Status::Ok,
                detail: format!("upstream key {state}"),
                fix: None,
                plain: "The settings for connecting other apps are fine.",
            }
        }
    }
}
