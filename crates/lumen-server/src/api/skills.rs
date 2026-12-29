use std::sync::Arc;

use axum::Json;
use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use lumen_skills::{Skill, Standing};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::error::{ApiError, ApiResult};
use crate::access::{Caller, Proof};
use crate::engine::Engine;

#[derive(Serialize, ToSchema)]
pub struct SkillsView {
    pub folder: String,
    pub skills: Vec<SkillView>,
    pub refused: Vec<RefusedSkill>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkillStanding {
    New,
    Changed,
    Approved,
}

#[derive(Serialize, ToSchema)]
pub struct SkillView {
    pub name: String,
    pub description: String,
    pub license: Option<String>,
    pub compatibility: Option<String>,
    pub asks_for: Option<String>,
    pub instructions: String,
    pub files: Vec<String>,
    pub leaves_out_git: bool,
    pub digest: String,
    pub standing: SkillStanding,
}

#[derive(Serialize, ToSchema)]
pub struct RefusedSkill {
    pub folder: String,
    pub reason: String,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SkillFileQuery {
    pub path: String,
}

#[derive(Serialize, ToSchema)]
pub struct SkillFile {
    pub text: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ApproveSkill {
    pub digest: String,
}

fn view(standing: Standing) -> SkillView {
    let (skill, standing): (&Skill, _) = match &standing {
        Standing::New(skill) => (skill, SkillStanding::New),
        Standing::Changed(skill) => (skill, SkillStanding::Changed),
        Standing::Approved(approved) => (approved.skill(), SkillStanding::Approved),
    };
    SkillView {
        name: skill.name().to_owned(),
        description: skill.description().to_owned(),
        license: skill.license().map(str::to_owned),
        compatibility: skill.compatibility().map(str::to_owned),
        asks_for: skill.asks_for().map(str::to_owned),
        instructions: skill.preview().to_owned(),
        files: skill.files().map(str::to_owned).collect(),
        leaves_out_git: skill.leaves_out_git(),
        digest: skill.digest().to_owned(),
        standing,
    }
}

async fn on_disk<T: Send + 'static>(
    work: impl FnOnce() -> lumen_core::Result<T> + Send + 'static,
) -> ApiResult<T> {
    let done = tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| ApiError::from(lumen_core::Error::Invalid(e.to_string())))?;
    Ok(done?)
}

#[utoipa::path(get, path = "/v1/skills", responses((status = 200, body = SkillsView)))]
pub async fn list_skills(
    State(e): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
) -> ApiResult<Json<SkillsView>> {
    caller.require_everything()?;
    on_disk(move || {
        let shelf = e.skills()?;
        Ok(Json(SkillsView {
            folder: e.skills_folder().display().to_string(),
            skills: shelf.skills.into_iter().map(view).collect(),
            refused: shelf
                .refused
                .into_iter()
                .map(|(folder, refusal)| RefusedSkill {
                    folder: folder.display().to_string(),
                    reason: refusal.to_string(),
                })
                .collect(),
        }))
    })
    .await
}

#[utoipa::path(get, path = "/v1/skills/{name}/file", params(("name" = String, Path), SkillFileQuery), responses((status = 200, body = SkillFile)))]
pub async fn skill_file(
    State(e): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
    Path(name): Path<String>,
    Query(query): Query<SkillFileQuery>,
) -> ApiResult<Json<SkillFile>> {
    caller.require_everything()?;
    on_disk(move || {
        let text = e
            .skill(&name)?
            .preview_file(&query.path)
            .map_err(|refusal| lumen_core::Error::Invalid(refusal.to_string()))?;
        Ok(Json(SkillFile { text }))
    })
    .await
}

#[utoipa::path(put, path = "/v1/skills/{name}/approval", params(("name" = String, Path)), request_body = ApproveSkill, responses((status = 204)))]
pub async fn approve_skill(
    State(e): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
    Extension(proof): Extension<Proof>,
    Path(name): Path<String>,
    Json(body): Json<ApproveSkill>,
) -> ApiResult<StatusCode> {
    caller.require_everything()?;
    proof.proven_caller()?;
    on_disk(move || e.approve_skill(&name, &body.digest, &caller.principal())).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/v1/skills/{name}/approval", params(("name" = String, Path)), responses((status = 204)))]
pub async fn forget_skill(
    State(e): State<Arc<Engine>>,
    Extension(caller): Extension<Caller>,
    Path(name): Path<String>,
) -> ApiResult<StatusCode> {
    caller.require_everything()?;
    on_disk(move || e.forget_skill(&name)).await?;
    Ok(StatusCode::NO_CONTENT)
}
