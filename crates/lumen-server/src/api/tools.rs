use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use lumen_actions::Class;
use lumen_core::Error;
use lumen_mcp_client::{Dropped, Standing};
use lumen_store::{LOCAL_WORKSPACE, ToolRoute, ToolServer};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use super::connections::{filled, read, secret, to_the_end};
use super::error::ApiResult;
use super::routes::owner_only;
use crate::access::{Caller, Proof};
use crate::engine::Engine;
use crate::secrets::Secret;
use crate::sign_in::{OwnClient, SignInState};
use crate::tools::{Look, SavedServer, SeenTool, ToolSecret, ToolServerInput, allowed_by};

type S = State<Arc<Engine>>;
type C = Extension<Caller>;

const SERVER: &str = "the tool server";

#[derive(Clone, Copy, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolRouteKind {
    Program,
    PublicWeb,
    LocalWeb,
}

#[derive(Clone, Copy, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolClass {
    ReadOutside,
    Undoable,
    Irreversible,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolStanding {
    New,
    Changed,
    Approved,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewToolServerBody {
    pub name: String,
    pub route: ToolRouteKind,
    pub command: Option<Vec<String>>,
    pub url: Option<String>,
    #[schema(write_only)]
    pub key: Option<String>,
    #[schema(write_only)]
    pub variables: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolServerChangeBody {
    pub enabled: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolSecretBody {
    #[schema(write_only)]
    pub key: Option<String>,
    #[schema(write_only)]
    pub variables: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolApprovalBody {
    pub digest: String,
    pub class: Option<ToolClass>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolSignInBody {
    pub client_id: Option<String>,
    #[schema(write_only)]
    pub client_secret: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ToolSignInPage {
    pub host: String,
    pub rights: Vec<String>,
    pub page: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolSignInState {
    NotStarted,
    Waiting,
    Done,
    Failed,
}

#[derive(Serialize, ToSchema)]
pub struct ToolSignIn {
    pub state: ToolSignInState,
    pub notice: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ToolServerView {
    pub id: String,
    pub name: String,
    pub route: ToolRouteKind,
    pub command: Option<Vec<String>>,
    pub url: Option<String>,
    pub enabled: bool,
    pub has_key: bool,
    pub created_at: i64,
    pub notice: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ToolView {
    pub name: String,
    pub title: Option<String>,
    pub description: String,
    #[schema(value_type = Object)]
    pub parameters: Value,
    pub digest: String,
    pub standing: ToolStanding,
    pub class: Option<ToolClass>,
}

#[derive(Serialize, ToSchema)]
pub struct DroppedTool {
    pub name: String,
    pub reason: String,
}

#[derive(Serialize, ToSchema)]
pub struct ToolsSeen {
    pub sign_in_needed: bool,
    pub tools: Vec<ToolView>,
    pub dropped: Vec<DroppedTool>,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectToolServer {
    pub id: String,
    pub name: String,
    pub route: ToolRouteKind,
    pub enabled: bool,
    pub allowed: bool,
}

impl From<ToolClass> for Class {
    fn from(class: ToolClass) -> Self {
        match class {
            ToolClass::ReadOutside => Class::ReadOutside,
            ToolClass::Undoable => Class::Undoable,
            ToolClass::Irreversible => Class::Irreversible,
        }
    }
}

fn shown_class(class: Class) -> Option<ToolClass> {
    match class {
        Class::ReadInside => None,
        Class::ReadOutside => Some(ToolClass::ReadOutside),
        Class::Undoable => Some(ToolClass::Undoable),
        Class::Irreversible => Some(ToolClass::Irreversible),
    }
}

fn kind(route: &ToolRoute) -> ToolRouteKind {
    match route {
        ToolRoute::Program { .. } => ToolRouteKind::Program,
        ToolRoute::PublicWeb { .. } => ToolRouteKind::PublicWeb,
        ToolRoute::LocalWeb { .. } => ToolRouteKind::LocalWeb,
    }
}

fn view(server: ToolServer, notice: Option<&str>) -> ToolServerView {
    let route = kind(&server.route);
    let (command, url) = match server.route {
        ToolRoute::Program { command } => (Some(command), None),
        ToolRoute::PublicWeb { url } | ToolRoute::LocalWeb { url } => (None, Some(url)),
    };
    ToolServerView {
        id: server.id,
        name: server.name,
        route,
        command,
        url,
        enabled: server.enabled,
        has_key: server.secret_ref.is_some(),
        created_at: server.created_at,
        notice: notice.map(String::from),
    }
}

fn saved(saved: SavedServer) -> Json<ToolServerView> {
    Json(view(saved.server, saved.notice))
}

fn tool_view(tool: SeenTool) -> ToolView {
    let definition = tool.definition;
    ToolView {
        name: definition.name().to_owned(),
        title: definition.title().map(String::from),
        description: definition.description().to_owned(),
        parameters: definition.parameters().clone(),
        digest: definition.digest().to_owned(),
        standing: match tool.standing {
            Standing::New => ToolStanding::New,
            Standing::Changed => ToolStanding::Changed,
            Standing::Approved(_) => ToolStanding::Approved,
        },
        class: tool.class.and_then(shown_class),
    }
}

fn dropped(tool: Dropped) -> DroppedTool {
    DroppedTool {
        name: tool.name,
        reason: tool.reason,
    }
}

fn route(
    kind: ToolRouteKind,
    command: Option<Vec<String>>,
    url: Option<String>,
) -> Result<ToolRoute, Error> {
    match (kind, command, filled(url)) {
        (ToolRouteKind::Program, Some(command), None) => Ok(ToolRoute::Program { command }),
        (ToolRouteKind::PublicWeb, None, Some(url)) => Ok(ToolRoute::PublicWeb { url }),
        (ToolRouteKind::LocalWeb, None, Some(url)) => Ok(ToolRoute::LocalWeb { url }),
        _ => Err(Error::Invalid(
            "a program needs a command and no address; a server at an address needs only the address"
                .into(),
        )),
    }
}

fn tool_secret(
    key: Option<String>,
    variables: Option<BTreeMap<String, String>>,
) -> Result<Option<ToolSecret>, Error> {
    match (secret(key)?, variables.filter(|v| !v.is_empty())) {
        (None, None) => Ok(None),
        (Some(key), None) => Ok(Some(ToolSecret::Key(key))),
        (None, Some(variables)) => variables
            .into_iter()
            .map(|(name, value)| Ok((name, Secret::new(value)?)))
            .collect::<Result<_, Error>>()
            .map(|variables| Some(ToolSecret::Variables(variables))),
        (Some(_), Some(_)) => Err(Error::Invalid("give a key or variables, not both".into())),
    }
}

#[utoipa::path(get, path = "/v1/tool-servers", responses((status = 200, body = Vec<ToolServerView>)))]
pub async fn list_tool_servers(
    State(e): S,
    Extension(caller): C,
) -> ApiResult<Json<Vec<ToolServerView>>> {
    owner_only(&caller)?;
    let servers = e.store.tool_servers(LOCAL_WORKSPACE)?;
    Ok(Json(servers.into_iter().map(|s| view(s, None)).collect()))
}

#[utoipa::path(post, path = "/v1/tool-servers", request_body = NewToolServerBody, responses(
    (status = 201, description = "the server is saved, turned off and in no project", body = ToolServerView),
    (status = 400, body = super::error::Problem),
    (status = 403, body = super::error::Problem),
    (status = 409, body = super::error::Problem)))]
pub async fn add_tool_server(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    body: Result<Json<NewToolServerBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<ToolServerView>)> {
    owner_only(&caller)?;
    proof.proven_caller()?;
    let body = read(body, SERVER)?;
    let input = ToolServerInput {
        name: body.name.trim().into(),
        route: route(body.route, body.command, body.url)?,
        secret: tool_secret(body.key, body.variables)?,
    };
    let made = to_the_end(
        async move { e.add_tool_server(&caller, input).await },
        SERVER,
    )
    .await?;
    Ok((StatusCode::CREATED, saved(made)))
}

#[utoipa::path(patch, path = "/v1/tool-servers/{id}", params(("id" = String, Path)), request_body = ToolServerChangeBody,
    responses((status = 200, body = ToolServerView), (status = 403, body = super::error::Problem), (status = 404, body = super::error::Problem)))]
pub async fn change_tool_server(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    body: Result<Json<ToolServerChangeBody>, JsonRejection>,
) -> ApiResult<Json<ToolServerView>> {
    owner_only(&caller)?;
    let enabled = read(body, SERVER)?.enabled;
    if enabled {
        proof.proven_caller()?;
    }
    Ok(Json(view(
        e.enable_tool_server(&caller, &id, enabled)?,
        None,
    )))
}

#[utoipa::path(delete, path = "/v1/tool-servers/{id}", params(("id" = String, Path)),
    responses((status = 204), (status = 403, body = super::error::Problem), (status = 404, body = super::error::Problem),
        (status = 500, body = super::error::Problem)))]
pub async fn remove_tool_server(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    owner_only(&caller)?;
    to_the_end(
        async move { e.remove_tool_server(&caller, &id).await },
        SERVER,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(put, path = "/v1/tool-servers/{id}/key", params(("id" = String, Path)), request_body = ToolSecretBody,
    responses((status = 200, description = "the new key replaces the old one; an empty body removes it", body = ToolServerView),
        (status = 400, body = super::error::Problem), (status = 403, body = super::error::Problem), (status = 404, body = super::error::Problem)))]
pub async fn replace_tool_key(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    body: Result<Json<ToolSecretBody>, JsonRejection>,
) -> ApiResult<Json<ToolServerView>> {
    owner_only(&caller)?;
    let body = read(body, SERVER)?;
    let secret = tool_secret(body.key, body.variables)?;
    if secret.is_some() {
        proof.proven_caller()?;
    }
    let changed = to_the_end(
        async move { e.replace_tool_secret(&caller, &id, secret).await },
        SERVER,
    )
    .await?;
    Ok(saved(changed))
}

#[utoipa::path(post, path = "/v1/tool-servers/{id}/look", params(("id" = String, Path)),
    responses((status = 200, description = "the server was started or asked once, and these are its tools", body = ToolsSeen),
        (status = 403, body = super::error::Problem), (status = 404, body = super::error::Problem), (status = 502, body = super::error::Problem)))]
pub async fn look_at_tools(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
) -> ApiResult<Json<ToolsSeen>> {
    owner_only(&caller)?;
    proof.proven_caller()?;
    let look = to_the_end(async move { e.look_at_tools(&caller, &id).await }, SERVER).await?;
    Ok(Json(match look {
        Look::SignInNeeded => ToolsSeen {
            sign_in_needed: true,
            tools: Vec::new(),
            dropped: Vec::new(),
        },
        Look::Tools {
            tools,
            dropped: left_out,
        } => ToolsSeen {
            sign_in_needed: false,
            tools: tools.into_iter().map(tool_view).collect(),
            dropped: left_out.into_iter().map(dropped).collect(),
        },
    }))
}

#[utoipa::path(post, path = "/v1/tool-servers/{id}/sign-in", params(("id" = String, Path)), request_body = ToolSignInBody,
    responses((status = 200, description = "where the sign-in happens and what it allows; page is missing when the sign-in server wants a client that you registered there yourself", body = ToolSignInPage),
        (status = 400, body = super::error::Problem), (status = 403, body = super::error::Problem), (status = 404, body = super::error::Problem), (status = 502, body = super::error::Problem)))]
pub async fn begin_tool_sign_in(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path(id): Path<String>,
    body: Result<Json<ToolSignInBody>, JsonRejection>,
) -> ApiResult<Json<ToolSignInPage>> {
    owner_only(&caller)?;
    proof.proven_caller()?;
    let body = read(body, "the sign-in")?;
    let own = match (filled(body.client_id), secret(body.client_secret)?) {
        (Some(id), secret) => Some(OwnClient { id, secret }),
        (None, None) => None,
        (None, Some(_)) => {
            return Err(Error::Invalid("a client secret needs its client id".into()).into());
        }
    };
    let start = to_the_end(
        async move { e.begin_sign_in(&caller, &id, own).await },
        "the sign-in",
    )
    .await?;
    Ok(Json(ToolSignInPage {
        host: start.host,
        rights: start.rights,
        page: start.page,
    }))
}

#[utoipa::path(get, path = "/v1/tool-servers/{id}/sign-in", params(("id" = String, Path)),
    responses((status = 200, body = ToolSignIn), (status = 403, body = super::error::Problem), (status = 404, body = super::error::Problem)))]
pub async fn tool_sign_in(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<ToolSignIn>> {
    owner_only(&caller)?;
    let (state, notice) = match e.sign_in_state(&caller, &id)? {
        None => (ToolSignInState::NotStarted, None),
        Some(SignInState::Waiting) => (ToolSignInState::Waiting, None),
        Some(SignInState::Done(notice)) => (ToolSignInState::Done, notice.map(String::from)),
        Some(SignInState::Failed(why)) => (ToolSignInState::Failed, Some(why)),
    };
    Ok(Json(ToolSignIn { state, notice }))
}

#[utoipa::path(put, path = "/v1/tool-servers/{id}/tools/{tool}", params(("id" = String, Path), ("tool" = String, Path)), request_body = ToolApprovalBody,
    responses((status = 204, description = "this exact definition may be used; any change asks again"),
        (status = 400, body = super::error::Problem), (status = 403, body = super::error::Problem), (status = 404, body = super::error::Problem)))]
pub async fn approve_tool(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path((id, tool)): Path<(String, String)>,
    body: Result<Json<ToolApprovalBody>, JsonRejection>,
) -> ApiResult<StatusCode> {
    owner_only(&caller)?;
    proof.proven_caller()?;
    let body = read(body, "the approval")?;
    e.approve_tool(
        &caller,
        &id,
        &tool,
        &body.digest,
        body.class.map(Class::from),
    )?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/v1/tool-servers/{id}/tools/{tool}", params(("id" = String, Path), ("tool" = String, Path)),
    responses((status = 204), (status = 403, body = super::error::Problem), (status = 404, body = super::error::Problem)))]
pub async fn withdraw_tool(
    State(e): S,
    Extension(caller): C,
    Path((id, tool)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    owner_only(&caller)?;
    e.withdraw_tool(&caller, &id, &tool)?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/v1/projects/{id}/tool-servers", params(("id" = String, Path)),
    responses((status = 200, description = "allowed is false when the project does not send text to servers on the internet, or uses no model", body = Vec<ProjectToolServer>),
        (status = 404, body = super::error::Problem)))]
pub async fn project_tool_servers(
    State(e): S,
    Extension(caller): C,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<ProjectToolServer>>> {
    let project = e.readable_project(&caller, &id)?;
    let servers = e.store.project_tool_servers(LOCAL_WORKSPACE, &id)?;
    Ok(Json(
        servers
            .into_iter()
            .map(|s| ProjectToolServer {
                allowed: !e.config.no_llm && allowed_by(project.llm_policy, &s.route),
                route: kind(&s.route),
                id: s.id,
                name: s.name,
                enabled: s.enabled,
            })
            .collect(),
    ))
}

#[utoipa::path(put, path = "/v1/projects/{id}/tool-servers/{server}", params(("id" = String, Path), ("server" = String, Path)),
    responses((status = 204), (status = 403, body = super::error::Problem), (status = 404, body = super::error::Problem)))]
pub async fn add_project_tool_server(
    State(e): S,
    Extension(caller): C,
    Extension(proof): Extension<Proof>,
    Path((id, server)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    owner_only(&caller)?;
    proof.proven_caller()?;
    e.link_tool_server(&caller, &id, &server, true)?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/v1/projects/{id}/tool-servers/{server}", params(("id" = String, Path), ("server" = String, Path)),
    responses((status = 204), (status = 403, body = super::error::Problem), (status = 404, body = super::error::Problem)))]
pub async fn remove_project_tool_server(
    State(e): S,
    Extension(caller): C,
    Path((id, server)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    e.link_tool_server(&caller, &id, &server, false)?;
    Ok(StatusCode::NO_CONTENT)
}
