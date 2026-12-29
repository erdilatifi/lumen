use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_core::config::PipelineConfig;
use lumen_store::{LOCAL_WORKSPACE, ProjectFile};
use serde::Serialize;
use utoipa::ToSchema;

use super::error::{ApiResult, Problem};
use crate::access::Caller;
use crate::engine::Engine;
use crate::sources::blocking_failed;

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

#[derive(Serialize, ToSchema)]
pub struct ImportedProjectFile {
    pub project_id: String,
    pub jobs: Vec<String>,
}

#[utoipa::path(get, path = "/v1/projects/{id}/export", tag = "projects", params(("id" = String, Path)),
    responses((status = 200, description = "the project as one file, which names what it leaves out", body = Object),
        (status = 400, description = "the project holds more text than a project file may", body = Problem),
        (status = 403, description = "not the owner or an admin key in group '*'", body = Problem),
        (status = 404, description = "no project this caller may use", body = Problem)))]
pub async fn export_project(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ProjectFile>> {
    caller.require_everything()?;
    let project = e.readable_project(&caller, &id)?;
    let store = e.store.clone();
    let file =
        tokio::task::spawn_blocking(move || store.export_project(LOCAL_WORKSPACE, &project.id))
            .await
            .map_err(blocking_failed)??;
    Ok(Json(file))
}

#[utoipa::path(post, path = "/v1/projects/import", tag = "projects", request_body = Object,
    responses((status = 201, description = "a new project on this computer only, with its documents stored and one indexing job for each set of them; what a job does not index is indexed when Lumen next starts", body = ImportedProjectFile),
        (status = 400, description = "the file is damaged, of another format, or too large", body = Problem),
        (status = 403, description = "not the owner or an admin key in group '*'", body = Problem),
        (status = 413, description = "the body is too large", body = Problem),
        (status = 422, description = "the body is not a project file", body = Problem)))]
pub async fn import_project(
    State(e): S,
    Extension(caller): C,
    Json(file): Json<ProjectFile>,
) -> ApiResult<(StatusCode, Json<ImportedProjectFile>)> {
    caller.require_everything()?;
    let pipeline = e.pipeline(None)?;
    e.embedder(&pipeline.embedder).await?;
    let store = e.store.clone();
    let by = caller.principal();
    let imported =
        tokio::task::spawn_blocking(move || store.import_project(LOCAL_WORKSPACE, &file, &by))
            .await
            .map_err(blocking_failed)??;
    let mut jobs = Vec::new();
    for collection_id in imported.collections {
        match index_import(&e, &collection_id, &pipeline) {
            Ok(job) => jobs.extend(job),
            Err(error) => {
                tracing::warn!(%collection_id, %error, "an import is indexed at the next start")
            }
        }
    }
    Ok((
        StatusCode::CREATED,
        Json(ImportedProjectFile {
            project_id: imported.project_id,
            jobs,
        }),
    ))
}

fn index_import(
    e: &Arc<Engine>,
    collection_id: &str,
    pipeline: &PipelineConfig,
) -> lumen_core::Result<Option<String>> {
    let Some(collection) = e.store.collection(collection_id)? else {
        return Ok(None);
    };
    let loaded = e.stored_documents(collection_id)?;
    if loaded.total == 0 {
        return Ok(None);
    }
    let (job, _) = e.start_ingest(collection, pipeline.clone(), None, |_| {
        std::future::ready(Ok(loaded))
    })?;
    Ok(Some(job.id))
}
