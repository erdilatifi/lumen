use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use axum::extract::{Extension, State};
use axum::{Json, http::StatusCode};
use lumen_core::crash;
use serde::Serialize;
use std::sync::Arc;
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult};
use crate::ServerConfig;
use crate::access::Caller;
use crate::doctor;
use crate::engine::Engine;

#[derive(Serialize, ToSchema)]
pub struct HelpInfo {
    pub version: String,
    pub channel: String,
    pub data_folder: String,
    pub has_log_files: bool,
    pub parts: Vec<DiskPart>,
    pub checks: Vec<HelpCheck>,
    pub crashes: Vec<CrashReport>,
}

#[derive(Serialize, ToSchema)]
pub struct DiskPart {
    pub name: String,
    pub bytes: u64,
}

#[derive(Serialize, ToSchema)]
pub struct HelpCheck {
    pub name: String,
    pub status: String,
    pub summary: String,
    pub fix: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct CrashReport {
    pub file: String,
    pub at_ms: u64,
    pub text: String,
}

#[utoipa::path(get, path = "/v1/help", responses((status = 200, body = HelpInfo)))]
pub async fn help(
    State(engine): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
) -> ApiResult<Json<HelpInfo>> {
    caller.require_everything()?;
    tokio::task::spawn_blocking(move || report(&engine.config))
        .await
        .map(Json)
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

fn report(config: &ServerConfig) -> HelpInfo {
    let version = env!("CARGO_PKG_VERSION");
    let data_dir =
        std::path::absolute(&config.data_dir).unwrap_or_else(|_| config.data_dir.clone());
    HelpInfo {
        version: version.into(),
        channel: channel(version).into(),
        data_folder: data_dir.display().to_string(),
        has_log_files: data_dir.join("server.log").is_file(),
        parts: parts(&data_dir, &config.models_dir),
        checks: doctor::machine(Some(config))
            .into_iter()
            .map(|c| HelpCheck {
                name: c.name.into(),
                status: c.status.label().into(),
                summary: c.plain.into(),
                fix: c.fix,
            })
            .collect(),
        crashes: crashes(&data_dir),
    }
}

fn channel(version: &str) -> &'static str {
    match version.contains('-') {
        true => "preview",
        false => "stable",
    }
}

const DOCUMENTS: &str = "Documents and history";
const INDEX: &str = "Search data";
const MODELS: &str = "Downloaded models";
const LOGS: &str = "Logs and crash files";
const OTHER: &str = "Other files";

fn part_of(entry: &str) -> &'static str {
    match entry {
        "indexes" => INDEX,
        name if name.starts_with("lumen.db") => DOCUMENTS,
        name if name == crash::FOLDER || name.ends_with(".log") => LOGS,
        _ => OTHER,
    }
}

fn parts(data_dir: &Path, models_dir: &Path) -> Vec<DiskPart> {
    let models = std::path::absolute(models_dir).unwrap_or_else(|_| models_dir.to_path_buf());
    let mut parts = [DOCUMENTS, INDEX, MODELS, LOGS, OTHER].map(|name| DiskPart {
        name: name.into(),
        bytes: 0,
    });
    let mut add = |name: &str, bytes: u64| {
        if let Some(part) = parts.iter_mut().find(|part| part.name == name) {
            part.bytes += bytes;
        }
    };
    add(MODELS, size(&models, None));
    for entry in entries(data_dir) {
        let name = entry.file_name().unwrap_or_default().to_string_lossy();
        add(part_of(&name), size(&entry, Some(&models)));
    }
    parts.into()
}

fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
}

fn size(path: &Path, skip: Option<&Path>) -> u64 {
    if skip == Some(path) {
        return 0;
    }
    match std::fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => entries(path).map(|entry| size(&entry, skip)).sum(),
        Ok(found) => found.len(),
        Err(_) => 0,
    }
}

fn crashes(data_dir: &Path) -> Vec<CrashReport> {
    let mut reports: Vec<CrashReport> = entries(&data_dir.join(crash::FOLDER))
        .filter(|path| path.extension().is_some_and(|kind| kind == "txt"))
        .filter_map(|path| {
            let written = std::fs::metadata(&path).ok()?.modified().ok()?;
            Some(CrashReport {
                file: path.file_name()?.to_str()?.to_string(),
                at_ms: written.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64,
                text: std::fs::read_to_string(&path).ok()?,
            })
        })
        .collect();
    reports.sort_by(|a, b| b.file.cmp(&a.file));
    reports
}
