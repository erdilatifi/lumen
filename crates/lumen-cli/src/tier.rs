use anyhow::Result;
use lumen_models::{LearnEnvelope, OrtPool, System};
use serde_json::{Value, json};

fn envelope(e: &LearnEnvelope) -> Value {
    json!({
        "ram_mb": e.ram_mb,
        "cpus": e.cpus,
        "parallel_jobs": e.parallel_jobs,
        "base": e.base.name(),
        "modes": e.modes.iter().map(|m| m.name()).collect::<Vec<_>>(),
        "precision": e.precision.name(),
        "labels_cap": e.labels_cap,
        "rehearsal_cap": e.rehearsal_cap,
        "candidates": e.candidates,
        "trigger_tokens": e.trigger_tokens,
    })
}

pub fn report(system: &System) -> Value {
    let settings = &system.settings;
    let effective = system.effective_class();
    let base = effective.learn_envelope().base;
    json!({
        "profile": system.profile.name(),
        "source": system.source.name(),
        "accelerator": {
            "kind": system.accelerator.kind.name(),
            "name": system.accelerator.name,
            "vram_mb": system.accelerator.vram_mb,
            "source": system.accel_source.name(),
        },
        "effective_class": effective.name(),
        "envelope": envelope(&effective.learn_envelope()),
        "base": {
            "id": base.name(),
            "repo": base.repo(),
            "licence": base.licence_status().name(),
        },
        "settings": {
            "cpu_budget": settings.cpu_budget,
            "tokio_max": settings.tokio_max,
            "ort_pool": match settings.ort_pool {
                OrtPool::Global => "global",
                OrtPool::Session => "session",
            },
            "embed_batch": settings.embed_batch,
            "embed_window_ms": settings.embed_window_ms,
            "latency_budget_ms": settings.latency_budget_ms,
            "vector_bits": settings.vector_bits,
        },
    })
}

pub fn accelerator_label(system: &System) -> String {
    match (
        &system.accelerator.vram_mb,
        system.accelerator.name.as_str(),
    ) {
        (Some(mb), name) => format!("{} {name} ({mb} MiB)", system.accelerator.kind.name()),
        (None, _) => system.accelerator.kind.name().to_string(),
    }
}

pub fn run(as_json: bool) -> Result<()> {
    let system = lumen_models::system();
    let value = report(system);
    if as_json {
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    let envelope = &value["envelope"];
    println!(
        "profile            {} ({})",
        value["profile"].as_str().unwrap_or_default(),
        value["source"].as_str().unwrap_or_default()
    );
    println!(
        "accelerator        {} ({})",
        accelerator_label(system),
        system.accel_source.name()
    );
    println!(
        "effective class    {}",
        value["effective_class"].as_str().unwrap_or_default()
    );
    println!(
        "checker base       {} ({})",
        value["base"]["id"].as_str().unwrap_or_default(),
        value["base"]["licence"].as_str().unwrap_or_default()
    );
    for key in [
        "ram_mb",
        "cpus",
        "parallel_jobs",
        "precision",
        "labels_cap",
        "rehearsal_cap",
        "candidates",
        "trigger_tokens",
    ] {
        println!("{key:<18} {}", envelope[key].to_string().trim_matches('"'));
    }
    println!(
        "modes              {}",
        envelope["modes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    );
    for (key, item) in value["settings"].as_object().into_iter().flatten() {
        println!("{key:<18} {}", item.to_string().trim_matches('"'));
    }
    Ok(())
}
