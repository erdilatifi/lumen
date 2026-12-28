use std::time::Duration;

use lumen_actions::Target;
use lumen_core::injection::strip_invisible;
use serde_json::{Map, Value, json};
use tokio::time::timeout;
use url::Url;

use crate::fault::Fault;
use crate::local::{Local, Program};
use crate::protocol::{
    self, HEADER_MISMATCH, LEGACY, MISSING_CAPABILITY, MODERN, Reply, Request, UNSUPPORTED_VERSION,
};
use crate::tool::{ApprovedTool, Listing, Origin, ServerName, header_value};
use crate::web::{Address, Reach, Web};
use crate::{Limits, fault::shown};

pub enum Route {
    Program(Program),
    Web(Address),
}

impl Route {
    fn shown(&self) -> String {
        match self {
            Route::Program(program) => program.argv.join(" "),
            Route::Web(address) => Url::parse(&address.url)
                .map(|url| format!("{}{}", url.origin().ascii_serialization(), url.path()))
                .unwrap_or_default(),
        }
    }

    fn identity(&self) -> String {
        match self {
            Route::Program(program) => json!({"program": program.argv}),
            Route::Web(address) => json!({
                "address": address.url,
                "this_computer": address.reach == Reach::ThisComputer,
            }),
        }
        .to_string()
    }
}

enum Link {
    Local(Local),
    Web(Web),
}

impl Link {
    async fn request(&self, request: &Request, limit: Duration) -> Result<Reply, Fault> {
        match self {
            Link::Local(local) => local.request(request, limit).await,
            Link::Web(web) => web.request(request, limit).await,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub text: String,
    pub failed: bool,
    pub cut: bool,
}

pub struct Connection {
    origin: Origin,
    address: String,
    link: Link,
    version: String,
    has_tools: bool,
    limits: Limits,
}

enum Probe {
    Modern { has_tools: bool },
    Older,
    Silent,
}

impl Connection {
    pub async fn open(server: ServerName, route: Route, limits: Limits) -> Result<Self, Fault> {
        let address = route.shown();
        let origin = Origin::new(server, &route.identity());
        let link = match route {
            Route::Program(program) => Link::Local(Local::start(&program, limits.message_bytes)?),
            Route::Web(web) => {
                Link::Web(Web::open(&web, limits.message_bytes, limits.start).await?)
            }
        };
        let mut connection = Self {
            origin,
            address,
            link,
            version: MODERN.into(),
            has_tools: false,
            limits,
        };
        match connection.probe(limits.probe).await? {
            Probe::Modern { has_tools } => connection.has_tools = has_tools,
            Probe::Older => connection.initialize().await?,
            Probe::Silent => connection.initialize_or_probe_again().await?,
        }
        Ok(connection)
    }

    pub fn server(&self) -> &ServerName {
        self.origin.server()
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn target(&self) -> Target {
        Target::Service {
            name: self.server().as_str().to_owned(),
            address: self.address.clone(),
        }
    }

    pub async fn tools(&self) -> Result<Listing, Fault> {
        if !self.has_tools {
            return Ok(Listing::default());
        }
        timeout(self.limits.list, self.list())
            .await
            .unwrap_or_else(|_| Err(Fault::Refused("its list of tools did not end".into())))
    }

    pub async fn call(
        &self,
        tool: &ApprovedTool,
        arguments: &Map<String, Value>,
    ) -> Result<Answer, Fault> {
        let definition = tool.definition();
        if definition.origin() != &self.origin {
            return Err(Fault::NotSent("the tool is of another server".into()));
        }
        let params = json!({"name": definition.name(), "arguments": arguments});
        let mut extra = tool.headers(arguments)?;
        extra.push(("Mcp-Name".into(), header_value(definition.name())));
        let result = self
            .ask("tools/call", params, extra, self.limits.call)
            .await?;
        self.answer(&result)
    }

    pub async fn close(self) {
        match self.link {
            Link::Local(local) => local.close().await,
            Link::Web(web) => web.close().await,
        }
    }

    async fn list(&self) -> Result<Listing, Fault> {
        let mut listing = Listing::default();
        let mut params = json!({});
        loop {
            let page = self
                .ask("tools/list", params, Vec::new(), self.limits.list)
                .await?;
            let tools = page["tools"]
                .as_array()
                .ok_or_else(|| Fault::Refused("it gave no list of tools".into()))?;
            if listing.tools.len() + listing.dropped.len() + tools.len() > self.limits.tools {
                return Err(Fault::Refused("it offers too many tools".into()));
            }
            for tool in tools {
                listing.add(&self.origin, tool)?;
            }
            match page["nextCursor"].as_str() {
                Some(cursor) => params = json!({"cursor": cursor}),
                None => return Ok(listing),
            }
        }
    }

    fn answer(&self, result: &Value) -> Result<Answer, Fault> {
        let parts = result["content"].as_array().map(Vec::as_slice);
        let structured = result.get("structuredContent");
        if parts.is_none() && structured.is_none() {
            return Err(Fault::Unknown("its answer has no content".into()));
        }
        let mut text: Vec<String> = parts.unwrap_or_default().iter().map(part).collect();
        if text.is_empty() {
            text.extend(structured.map(Value::to_string));
        }
        let text = strip_invisible(&text.join("\n"));
        let end = text.char_indices().nth(self.limits.answer_chars);
        Ok(Answer {
            failed: result["isError"] == true,
            cut: end.is_some(),
            text: end
                .map_or(text.as_str(), |(end, _)| &text[..end])
                .to_owned(),
        })
    }

    async fn ask(
        &self,
        method: &'static str,
        params: Value,
        extra: Vec<(String, String)>,
        limit: Duration,
    ) -> Result<Value, Fault> {
        let reply = self.send(method, params, extra, limit).await?;
        protocol::complete(reply.map_err(|error| error.fault())?)
    }

    async fn send(
        &self,
        method: &'static str,
        params: Value,
        extra: Vec<(String, String)>,
        limit: Duration,
    ) -> Result<Reply, Fault> {
        let Value::Object(mut params) = params else {
            return Err(Fault::NotSent("the request has no fields".into()));
        };
        let mut headers = Vec::new();
        if self.version == MODERN {
            params.insert("_meta".into(), protocol::modern_meta());
            headers.push(("Mcp-Method".into(), method.into()));
            headers.extend(extra);
        }
        if method != "initialize" {
            headers.push(("MCP-Protocol-Version".into(), self.version.clone()));
        }
        let request = Request {
            method,
            params,
            headers,
        };
        self.link.request(&request, limit).await
    }

    async fn probe(&self, limit: Duration) -> Result<Probe, Fault> {
        let reply = self
            .send("server/discover", json!({}), Vec::new(), limit)
            .await;
        let result = match reply {
            Ok(Ok(result)) => protocol::complete(result)?,
            Ok(Err(error)) => {
                return match error.code {
                    UNSUPPORTED_VERSION => older(&error.data["supported"]),
                    HEADER_MISMATCH | MISSING_CAPABILITY => Err(error.fault()),
                    _ => Ok(Probe::Older),
                };
            }
            Err(Fault::Refused(_)) => return Ok(Probe::Older),
            Err(Fault::Unknown(_)) => return Ok(Probe::Silent),
            Err(fault) => return Err(fault),
        };
        let versions = &result["supportedVersions"];
        if !versions.is_array() {
            return Ok(Probe::Older);
        }
        if speaks(versions, &[MODERN]) {
            let has_tools = result["capabilities"]["tools"].is_object();
            return Ok(Probe::Modern { has_tools });
        }
        older(versions)
    }

    async fn initialize_or_probe_again(&mut self) -> Result<(), Fault> {
        let refused = match self.initialize().await {
            Err(fault @ Fault::Refused(_)) => fault,
            done => return done,
        };
        self.version = MODERN.into();
        match self.probe(self.limits.probe).await? {
            Probe::Modern { has_tools } => {
                self.has_tools = has_tools;
                Ok(())
            }
            Probe::Older | Probe::Silent => Err(refused),
        }
    }

    async fn initialize(&mut self) -> Result<(), Fault> {
        self.version = LEGACY[0].into();
        let params = json!({
            "protocolVersion": self.version,
            "capabilities": {},
            "clientInfo": protocol::client_info(),
        });
        let result = self
            .ask("initialize", params, Vec::new(), self.limits.start)
            .await?;
        let version = result["protocolVersion"].as_str().unwrap_or_default();
        if !LEGACY.contains(&version) {
            return Err(unknown_versions(&result["protocolVersion"]));
        }
        self.version = version.to_owned();
        self.has_tools = result["capabilities"]["tools"].is_object();
        let ready = "notifications/initialized";
        match &self.link {
            Link::Local(local) => {
                local.answer_requests();
                local.notify(ready, json!({})).await
            }
            Link::Web(web) => {
                let headers = [("MCP-Protocol-Version".to_owned(), self.version.clone())];
                web.notify(ready, json!({}), &headers, self.limits.start)
                    .await
            }
        }
    }
}

fn speaks(versions: &Value, known: &[&str]) -> bool {
    let versions = versions.as_array().into_iter().flatten();
    versions
        .filter_map(Value::as_str)
        .any(|v| known.contains(&v))
}

fn older(versions: &Value) -> Result<Probe, Fault> {
    if speaks(versions, LEGACY) {
        Ok(Probe::Older)
    } else {
        Err(unknown_versions(versions))
    }
}

fn unknown_versions(versions: &Value) -> Fault {
    let versions = shown(&versions.to_string());
    Fault::Refused(format!("it speaks only unknown versions: {versions}"))
}

fn part(part: &Value) -> String {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    match part["type"].as_str() {
        Some("text") => text(&part["text"]),
        Some("resource_link") => format!("{} {}", text(&part["name"]), text(&part["uri"])),
        Some("resource") if part["resource"]["text"].is_string() => text(&part["resource"]["text"]),
        Some(kind @ ("image" | "audio" | "resource")) => format!("[{kind} left out]"),
        _ => "[unknown content left out]".into(),
    }
}
