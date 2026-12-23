use anyhow::Result;
use lumen_server::ServerConfig;
use lumen_server::doctor::{Check, Status, machine};
use serde_json::json;

use crate::settings::Settings;

pub fn config(settings: &Result<Settings>) -> Check {
    match settings {
        Ok(s) => Check {
            name: "config",
            status: Status::Ok,
            detail: s.file.as_ref().map_or("no lumen.toml".into(), |p| {
                format!("{} parses", p.display())
            }),
            fix: None,
            plain: "The settings file can be read.",
        },
        Err(e) => Check {
            name: "config",
            status: Status::Fail,
            detail: format!("{e:#}"),
            fix: Some(
                "fix the line named above, or run `lumen init --preset lite` for a fresh file"
                    .into(),
            ),
            plain: "The settings file cannot be read.",
        },
    }
}

pub fn run(first: Check, config: Option<&ServerConfig>, as_json: bool) -> Result<u8> {
    let mut checks = vec![first];
    checks.extend(machine(config));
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
