use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::{Result, now_ms};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::error::{ApiError, ApiResult};
use crate::access::Caller;
use crate::engine::Engine;
use crate::{backup, restore};

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Debug, Serialize, ToSchema)]
pub struct BackupStatus {
    pub daily_folder: Option<String>,
    pub saved: Vec<String>,
    pub restore_pending: bool,
    pub restore_error: Option<String>,
    pub previous: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OldCopies {
    pub removed: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BackupFolder {
    pub folder: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Exported {
    pub path: String,
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

async fn blocking<T: Send + 'static>(
    engine: Arc<Engine>,
    work: impl FnOnce(&Engine) -> Result<T> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(move || work(&engine))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(ApiError::from)
}

fn status(data_dir: &Path, daily: Option<PathBuf>) -> Result<BackupStatus> {
    Ok(BackupStatus {
        saved: daily
            .iter()
            .flat_map(|dir| backup::saved(dir))
            .map(|path| shown(&path))
            .collect(),
        daily_folder: daily.as_deref().map(shown),
        restore_pending: restore::pending(data_dir),
        restore_error: restore::failure(data_dir),
        previous: restore::previous(data_dir)?
            .iter()
            .map(|path| shown(path))
            .collect(),
    })
}

#[utoipa::path(get, path = "/v1/backup", responses((status = 200, body = BackupStatus)))]
pub async fn backup_status(State(e): S, Extension(caller): C) -> ApiResult<Json<BackupStatus>> {
    caller.require_everything()?;
    blocking(e, |e| status(&e.config.data_dir, backup::folder()))
        .await
        .map(Json)
}

#[utoipa::path(delete, path = "/v1/backup/old-copies",
    responses((status = 200, description = "the copies of all data made before an upgrade or a restore are deleted", body = OldCopies)))]
pub async fn delete_old_copies(State(e): S, Extension(caller): C) -> ApiResult<Json<OldCopies>> {
    caller.require_everything()?;
    blocking(e, |e| {
        let mut removed = e.store.database_copies()?;
        removed.extend(
            restore::previous(&e.config.data_dir)?
                .iter()
                .map(|path| shown(path)),
        );
        for copy in &removed {
            if Path::new(copy).is_dir() {
                std::fs::remove_dir_all(copy)?;
            } else {
                std::fs::remove_file(copy)?;
            }
        }
        Ok(OldCopies { removed })
    })
    .await
    .map(Json)
}

#[utoipa::path(post, path = "/v1/backup/export", request_body = BackupFolder, responses((status = 200, body = Exported)))]
pub async fn export_everything(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<BackupFolder>,
) -> ApiResult<Json<Exported>> {
    caller.require_everything()?;
    blocking(e, move |e| {
        backup::export(
            &e.store,
            &e.config.data_dir,
            Path::new(&body.folder),
            now_ms(),
        )
    })
    .await
    .map(|path| Json(Exported { path: shown(&path) }))
}

#[utoipa::path(post, path = "/v1/backup/restore", request_body = BackupFolder, responses((status = 202)))]
pub async fn prepare_restore(
    State(e): S,
    Extension(caller): C,
    Json(body): Json<BackupFolder>,
) -> ApiResult<StatusCode> {
    caller.require_everything()?;
    blocking(e, move |e| {
        restore::prepare(&e.config.data_dir, Path::new(&body.folder))
    })
    .await
    .map(|()| StatusCode::ACCEPTED)
}

#[utoipa::path(delete, path = "/v1/backup/restore", responses((status = 204)))]
pub async fn cancel_restore(State(e): S, Extension(caller): C) -> ApiResult<StatusCode> {
    caller.require_everything()?;
    blocking(e, |e| restore::cancel(&e.config.data_dir))
        .await
        .map(|()| StatusCode::NO_CONTENT)
}
