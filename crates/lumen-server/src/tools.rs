use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use lumen_actions::Class;
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result};
use lumen_mcp_client::{
    Address, Approval, Connection, Definition, Dropped, Fault, Grant, Limits, Listing, Program,
    Reach, Route, ServerName, Standing,
};
use lumen_store::{LOCAL_WORKSPACE, ToolRoute, ToolServer};
use reqwest::Url;
use zeroize::Zeroizing;

use crate::access::Caller;
use crate::connections::{refuse_key_in, refuse_key_like};
use crate::engine::Engine;
use crate::proxy::upstream::is_loopback;
use crate::secrets::Secret;
use crate::sign_in::WebKey;

const SHORTEST_KEY: usize = 8;
const KEY_IN_TEXT: &str =
    "a key may be entered only in its own field, not in the name, the address or the command";

pub enum ToolSecret {
    Key(Secret),
    Variables(BTreeMap<String, Secret>),
}

pub struct ToolServerInput {
    pub name: String,
    pub route: ToolRoute,
    pub secret: Option<ToolSecret>,
}

pub struct SavedServer {
    pub server: ToolServer,
    pub notice: Option<&'static str>,
}

pub struct SeenTool {
    pub definition: Definition,
    pub standing: Standing,
    pub class: Option<Class>,
}

pub enum Look {
    Tools {
        tools: Vec<SeenTool>,
        dropped: Vec<Dropped>,
    },
    SignInNeeded,
}

pub(crate) fn at_this_computer(caller: &Caller) -> Result<()> {
    if *caller != Caller::Owner {
        return Err(Error::Forbidden(
            "only the owner at this computer may change or start tool servers".into(),
        ));
    }
    Ok(())
}

fn check_place(route: &ToolRoute) -> Result<()> {
    let (url, here) = match route {
        ToolRoute::Program { .. } => return Ok(()),
        ToolRoute::PublicWeb { url } => (url, false),
        ToolRoute::LocalWeb { url } => (url, true),
    };
    let url = Url::parse(url.trim())
        .map_err(|e| Error::Invalid(format!("the address of a tool server is not valid: {e}")))?;
    let problem = match (here, is_loopback(&url)) {
        (true, false) => "this address is not on this computer",
        (false, true) => "an address on this computer must be added as one",
        (false, false) if url.scheme() != "https" => {
            "the address of a tool server on the internet must start with https://"
        }
        _ => return Ok(()),
    };
    Err(Error::Invalid(problem.into()))
}

fn check_variable(name: &str) -> Result<()> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let known = name.chars().all(plain) && !name.starts_with(|c: char| c.is_ascii_digit());
    if name.is_empty() || !known || name.to_ascii_uppercase().starts_with("LUMEN_") {
        return Err(Error::Invalid(
            "the name of a variable may have only letters, digits and '_', and may not start with a digit or with LUMEN_"
                .into(),
        ));
    }
    Ok(())
}

fn refuse_key_in_text(name: &str, route: &ToolRoute, secret: Option<&ToolSecret>) -> Result<()> {
    let mut texts = vec![Some(name)];
    match route {
        ToolRoute::Program { command } => texts.extend(command.iter().map(|p| Some(p.as_str()))),
        ToolRoute::PublicWeb { url } | ToolRoute::LocalWeb { url } => texts.push(Some(url)),
    }
    let keys: Vec<&Secret> = match secret {
        None => Vec::new(),
        Some(ToolSecret::Key(key)) => vec![key],
        Some(ToolSecret::Variables(variables)) => variables.values().collect(),
    };
    refuse_key_like(&texts)
        .and_then(|()| {
            keys.into_iter()
                .filter(|key| key.expose().len() >= SHORTEST_KEY)
                .try_for_each(|key| refuse_key_in(key, &texts))
        })
        .map_err(|_| Error::Invalid(KEY_IN_TEXT.into()))
}

fn as_entry(route: &ToolRoute, secret: ToolSecret) -> Result<Option<Secret>> {
    match (route, secret) {
        (ToolRoute::Program { .. }, ToolSecret::Variables(variables)) => {
            if variables.is_empty() {
                return Ok(None);
            }
            variables.keys().try_for_each(|name| check_variable(name))?;
            let shown: BTreeMap<&str, &str> = variables
                .iter()
                .map(|(name, value)| (name.as_str(), value.expose()))
                .collect();
            let text = serde_json::to_string(&shown).map_err(|e| Error::Storage(e.to_string()))?;
            Secret::new(Zeroizing::new(text).as_str()).map(Some)
        }
        (ToolRoute::PublicWeb { .. } | ToolRoute::LocalWeb { .. }, ToolSecret::Key(key)) => {
            if Grant::from_kept(key.expose()).is_some() {
                return Err(Error::Invalid("this is not a key of a tool server".into()));
            }
            Ok(Some(key))
        }
        (ToolRoute::Program { .. }, ToolSecret::Key(_)) => Err(Error::Invalid(
            "a program takes its keys as named variables".into(),
        )),
        (_, ToolSecret::Variables(_)) => Err(Error::Invalid(
            "a tool server at an address takes one key and no variables".into(),
        )),
    }
}

fn variables(entry: Option<&Secret>) -> Result<Vec<(String, String)>> {
    let Some(entry) = entry else {
        return Ok(Vec::new());
    };
    serde_json::from_str::<BTreeMap<String, String>>(entry.expose())
        .map(|variables| variables.into_iter().collect())
        .map_err(|_| Error::Storage("a key in the keychain is damaged".into()))
}

pub fn allowed_by(policy: LlmPolicy, route: &ToolRoute) -> bool {
    match policy {
        LlmPolicy::NoLlm => false,
        LlmPolicy::LocalOnly | LlmPolicy::AskEachTime => {
            !matches!(route, ToolRoute::PublicWeb { .. })
        }
        LlmPolicy::RemoteAllowed => true,
    }
}

pub(crate) fn server_name(server: &ToolServer) -> Result<ServerName> {
    ServerName::new(&server.name)
        .ok_or_else(|| Error::Storage("the name of a tool server is damaged".into()))
}

pub(crate) async fn listed(name: ServerName, route: Route) -> std::result::Result<Listing, Fault> {
    let connection = Connection::open(name, route, Limits::default()).await?;
    let listing = connection.tools().await;
    connection.close().await;
    listing
}

impl Engine {
    pub(crate) fn saved_server(&self, id: &str) -> Result<ToolServer> {
        self.store
            .tool_server(LOCAL_WORKSPACE, id)?
            .ok_or_else(|| Error::NotFound(format!("tool server '{id}'")))
    }

    fn tool_home(&self, server: &ToolServer) -> PathBuf {
        self.config.data_dir.join("tools").join(&server.id)
    }

    fn drop_tool_home(&self, server: &ToolServer) {
        if let Err(error) = std::fs::remove_dir_all(self.tool_home(server))
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(server = %server.id, %error, "the folder of a tool server was not removed");
        }
    }

    pub async fn add_tool_server(
        self: &Arc<Self>,
        caller: &Caller,
        input: ToolServerInput,
    ) -> Result<SavedServer> {
        at_this_computer(caller)?;
        let ToolServerInput {
            name,
            route,
            secret,
        } = input;
        check_place(&route)?;
        refuse_key_in_text(&name, &route, secret.as_ref())?;
        let entry = match secret {
            Some(secret) => as_entry(&route, secret)?,
            None => None,
        };
        let (secret_ref, notice) = self.keep_key(entry).await?;
        let made = self.store.create_tool_server(
            LOCAL_WORKSPACE,
            &name,
            &route,
            secret_ref.as_ref(),
            &caller.principal(),
        );
        match made {
            Ok(server) => Ok(SavedServer { server, notice }),
            Err(error) => {
                self.drop_key(secret_ref).await;
                Err(error)
            }
        }
    }

    pub fn enable_tool_server(
        &self,
        caller: &Caller,
        id: &str,
        enabled: bool,
    ) -> Result<ToolServer> {
        at_this_computer(caller)?;
        self.store.enable_tool_server(LOCAL_WORKSPACE, id, enabled)
    }

    pub async fn replace_tool_secret(
        self: &Arc<Self>,
        caller: &Caller,
        id: &str,
        secret: Option<ToolSecret>,
    ) -> Result<SavedServer> {
        at_this_computer(caller)?;
        let held = self.sign_ins.held(id);
        let _held = held.lock().await;
        let saved = self.saved_server(id)?;
        refuse_key_in_text(&saved.name, &saved.route, secret.as_ref())?;
        let entry = match secret {
            Some(secret) => as_entry(&saved.route, secret)?,
            None => None,
        };
        self.sign_ins.end(id);
        let (secret_ref, notice) = self.keep_key(entry).await?;
        let replaced =
            self.store
                .replace_tool_server_secret(LOCAL_WORKSPACE, id, secret_ref.as_ref());
        match replaced {
            Ok(old) => {
                self.drop_key(old).await;
                Ok(SavedServer {
                    server: self.saved_server(id)?,
                    notice,
                })
            }
            Err(error) => {
                self.drop_key(secret_ref).await;
                Err(error)
            }
        }
    }

    pub async fn remove_tool_server(self: &Arc<Self>, caller: &Caller, id: &str) -> Result<()> {
        at_this_computer(caller)?;
        let turn = self.sign_ins.held(id);
        let mut held = turn.lock().await;
        let saved = self.saved_server(id)?;
        if let Some(name) = saved.secret_ref.clone() {
            self.with_secrets(move |s| s.remove(&name)).await?;
        }
        let left = self.store.delete_tool_server(LOCAL_WORKSPACE, id)?;
        self.sign_ins.end(id);
        *held = None;
        self.drop_tool_home(&saved);
        self.drop_key(left.filter(|left| Some(left) != saved.secret_ref.as_ref()))
            .await;
        Ok(())
    }

    async fn tool_route(
        self: &Arc<Self>,
        server: &ToolServer,
        refused: Option<String>,
    ) -> Result<Option<Route>> {
        let address = |url: &str, reach| Address {
            url: url.to_owned(),
            token: None,
            reach,
        };
        let address = match &server.route {
            ToolRoute::Program { command } => {
                let entry = self.kept_secret(server).await?;
                return Ok(Some(Route::Program(Program {
                    argv: command.clone(),
                    secrets: variables(entry.as_ref())?,
                    home: self.tool_home(server),
                })));
            }
            ToolRoute::PublicWeb { url } => address(url, Reach::Public),
            ToolRoute::LocalWeb { url } => address(url, Reach::ThisComputer),
        };
        let (engine, id) = (self.clone(), server.id.clone());
        let key = tokio::spawn(async move { engine.web_key(&id, refused).await })
            .await
            .map_err(|_| Error::Storage("the key of a tool server could not be used".into()))??;
        Ok(match key {
            WebKey::SignInNeeded => None,
            WebKey::Nothing => Some(Route::Web(address)),
            WebKey::Key(token) => Some(Route::Web(Address {
                token: Some(token),
                ..address
            })),
        })
    }

    async fn list_of(self: &Arc<Self>, server: &ToolServer) -> Result<Option<Listing>> {
        let mut refused = None;
        loop {
            let Some(route) = self.tool_route(server, refused.clone()).await? else {
                return Ok(None);
            };
            let used = match &route {
                Route::Web(address) => address.token.clone(),
                Route::Program(_) => None,
            };
            match listed(server_name(server)?, route).await {
                Ok(listing) => return Ok(Some(listing)),
                Err(Fault::SignInNeeded(_)) if refused.is_none() && used.is_some() => {
                    refused = used;
                }
                Err(Fault::SignInNeeded(_)) => return Ok(None),
                Err(fault) => return Err(Error::Upstream(fault.to_string())),
            }
        }
    }

    pub async fn look_at_tools(self: &Arc<Self>, caller: &Caller, id: &str) -> Result<Look> {
        at_this_computer(caller)?;
        let server = self.saved_server(id)?;
        let listing = self.list_of(&server).await;
        if self.store.tool_server(LOCAL_WORKSPACE, id)?.is_none() {
            self.drop_tool_home(&server);
        }
        let Some(listing) = listing? else {
            return Ok(Look::SignInNeeded);
        };
        let mut approvals: BTreeMap<String, Approval> = self
            .store
            .tool_approvals(LOCAL_WORKSPACE, id)?
            .into_iter()
            .map(|a| {
                let approval = Approval {
                    digest: a.digest,
                    class: a.class,
                };
                (a.tool, approval)
            })
            .collect();
        let tools = listing
            .tools
            .into_iter()
            .map(|definition| {
                let approval = approvals.remove(definition.name());
                SeenTool {
                    standing: definition.standing(approval.as_ref()),
                    class: approval.and_then(|a| a.class),
                    definition,
                }
            })
            .collect();
        Ok(Look::Tools {
            tools,
            dropped: listing.dropped,
        })
    }

    pub fn approve_tool(
        &self,
        caller: &Caller,
        id: &str,
        tool: &str,
        digest: &str,
        class: Option<Class>,
    ) -> Result<()> {
        at_this_computer(caller)?;
        if class == Some(Class::ReadInside) {
            return Err(Error::Invalid(
                "a tool of another maker works outside the project, so it cannot be classed as reading inside it"
                    .into(),
            ));
        }
        self.store.approve_tool(
            LOCAL_WORKSPACE,
            id,
            tool,
            digest,
            class,
            &caller.principal(),
        )
    }

    pub fn withdraw_tool(&self, caller: &Caller, id: &str, tool: &str) -> Result<()> {
        at_this_computer(caller)?;
        self.store.withdraw_tool_approval(LOCAL_WORKSPACE, id, tool)
    }

    pub fn link_tool_server(
        &self,
        caller: &Caller,
        project: &str,
        server: &str,
        linked: bool,
    ) -> Result<()> {
        at_this_computer(caller)?;
        match linked {
            true => self
                .store
                .add_project_tool_server(LOCAL_WORKSPACE, project, server),
            false => self
                .store
                .remove_project_tool_server(LOCAL_WORKSPACE, project, server),
        }
    }
}
