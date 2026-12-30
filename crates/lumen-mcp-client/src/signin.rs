use std::collections::BTreeSet;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderValue};
use reqwest::{Client as Http, StatusCode};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::time::timeout;
use url::Url;
use url::form_urlencoded::{Serializer, byte_serialize, parse};
use uuid::Uuid;

use crate::challenge::Challenge;
use crate::fault::{Fault, shown};
use crate::web::{self, Address, Reach};

const LIMIT: Duration = Duration::from_secs(20);
const MAX_BYTES: usize = 256 * 1024;
const FORM: &str = "application/x-www-form-urlencoded";
const KEPT: &str = "lumen-sign-in-1:";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Proof {
    Nothing,
    Basic,
    Post,
}

impl Proof {
    fn of(name: &str) -> Option<Self> {
        match name {
            "none" => Some(Proof::Nothing),
            "client_secret_basic" => Some(Proof::Basic),
            "client_secret_post" => Some(Proof::Post),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Proof::Nothing => "none",
            Proof::Basic => "client_secret_basic",
            Proof::Post => "client_secret_post",
        }
    }
}

#[derive(Clone)]
pub struct Client {
    issuer: String,
    id: String,
    secret: Option<String>,
    proof: Proof,
}

impl Client {
    pub fn issuer(&self) -> &str {
        &self.issuer
    }
}

pub struct SignInServer {
    url: String,
    reach: Reach,
    resource: String,
    scope: BTreeSet<String>,
    issuer: String,
    host: String,
    page: Url,
    token: String,
    register: Option<String>,
    proofs: Vec<Proof>,
    names_itself: bool,
}

pub struct SignIn {
    server: SignInServer,
    client: Client,
    redirect: String,
    state: String,
    verifier: String,
    page: Url,
}

#[derive(Clone)]
pub struct Grant {
    url: String,
    reach: Reach,
    resource: String,
    token_url: String,
    client: Client,
    scope: BTreeSet<String>,
    access: String,
    refresh: Option<String>,
    ends: Option<SystemTime>,
}

impl SignInServer {
    pub async fn find(
        address: &Address,
        challenge: &Challenge,
        earlier: Option<&Grant>,
        limit: Duration,
    ) -> Result<Self, Fault> {
        timeout(limit, Self::search(address, challenge, earlier))
            .await
            .unwrap_or_else(|_| Err(late()))
    }

    async fn search(
        address: &Address,
        challenge: &Challenge,
        earlier: Option<&Grant>,
    ) -> Result<Self, Fault> {
        let url = web::checked(&address.url, address.reach)?;
        let reach = address.reach;
        let places = match &challenge.metadata {
            Some(place) => vec![place.clone()],
            None => resource_places(&url),
        };
        let about = first(&places, reach, |about| {
            about["resource"].as_str().is_some_and(|r| covers(r, &url))
        })
        .await?;
        let issuer = about["authorization_servers"][0]
            .as_str()
            .ok_or_else(|| refused("it does not say where to sign in"))?;
        let issuer_url = issuer_url(issuer, reach)?;
        let rules = first(&issuer_places(&issuer_url), reach, |rules| {
            rules["issuer"] == issuer
        })
        .await?;
        let methods = words(&rules["code_challenge_methods_supported"]);
        if !methods.contains("S256") {
            return Err(refused("its sign-in does not protect the code"));
        }
        let place = |name: &str| {
            let place = rules[name].as_str().map(str::to_owned);
            place.ok_or_else(|| refused("its sign-in is not complete"))
        };
        let mut scope = match &challenge.scope {
            Some(scope) => scope.split_whitespace().map(str::to_owned).collect(),
            None => words(&about["scopes_supported"]),
        };
        if let Some(earlier) = earlier.filter(|grant| grant.url == address.url) {
            scope.extend(earlier.scope.iter().cloned());
        }
        if !scope.is_empty() && words(&rules["scopes_supported"]).contains("offline_access") {
            scope.insert("offline_access".into());
        }
        let proofs = match &rules["token_endpoint_auth_methods_supported"] {
            Value::Null => vec![Proof::Nothing, Proof::Basic],
            names => words(names).iter().filter_map(|n| Proof::of(n)).collect(),
        };
        Ok(Self {
            url: address.url.clone(),
            reach,
            resource: about["resource"].as_str().unwrap_or_default().to_owned(),
            scope,
            issuer: issuer.to_owned(),
            host: issuer_url.authority().to_owned(),
            page: open(&place("authorization_endpoint")?, reach).await?.1,
            token: place("token_endpoint")?,
            register: place("registration_endpoint").ok(),
            proofs,
            names_itself: rules["authorization_response_iss_parameter_supported"] == true,
        })
    }

    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn scope(&self) -> &BTreeSet<String> {
        &self.scope
    }

    pub fn registers(&self) -> bool {
        self.register.is_some()
    }

    pub fn client(&self, id: String, secret: Option<String>) -> Result<Client, Fault> {
        let proof = match &secret {
            None => Some(Proof::Nothing),
            Some(_) => self.with_secret(),
        };
        Ok(Client {
            issuer: self.issuer.clone(),
            id,
            secret,
            proof: proof.ok_or_else(|| refused("it knows no way to use a client secret"))?,
        })
    }

    pub async fn register(&self, redirect: &str) -> Result<Client, Fault> {
        let place = self
            .register
            .as_ref()
            .ok_or_else(|| refused("it needs a client id that you get from its maker"))?;
        let open_client = self.proofs.contains(&Proof::Nothing);
        let proof = open_client
            .then_some(Proof::Nothing)
            .or_else(|| self.with_secret())
            .ok_or_else(|| refused("it knows no way for Lumen to name itself"))?;
        let body = json!({
            "client_name": "Lumen",
            "application_type": "native",
            "redirect_uris": [redirect],
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": proof.name(),
        });
        let (http, url) = open(place, self.reach).await?;
        let ask = http.post(url).header(CONTENT_TYPE, "application/json");
        let (status, reply) = exchange(ask.body(body.to_string())).await?;
        if !status.is_success() {
            return Err(not_given(status, &reply));
        }
        let id = reply["client_id"]
            .as_str()
            .ok_or_else(|| refused("it gave no client id"))?;
        let secret = reply["client_secret"].as_str().map(str::to_owned);
        let given = reply["token_endpoint_auth_method"].as_str();
        let proof = given.map_or(Some(proof), Proof::of);
        match (proof, &secret) {
            (Some(Proof::Nothing), _) | (Some(_), Some(_)) => {}
            _ => return Err(refused("it gave a client that Lumen cannot use")),
        }
        Ok(Client {
            issuer: self.issuer.clone(),
            id: id.to_owned(),
            secret: secret.filter(|_| proof != Some(Proof::Nothing)),
            proof: proof.unwrap_or(Proof::Nothing),
        })
    }

    pub fn begin(self, client: Client, redirect: &str) -> Result<SignIn, Fault> {
        if client.issuer != self.issuer {
            return Err(Fault::NotSent(
                "the client belongs to another sign-in server".into(),
            ));
        }
        let (state, verifier) = (random(), random());
        let mut page = self.page.clone();
        page.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &client.id)
            .append_pair("redirect_uri", redirect)
            .append_pair("state", &state)
            .append_pair("code_challenge", &hashed(&verifier))
            .append_pair("code_challenge_method", "S256")
            .append_pair("resource", &self.resource);
        if !self.scope.is_empty() {
            page.query_pairs_mut()
                .append_pair("scope", &joined(&self.scope));
        }
        Ok(SignIn {
            server: self,
            client,
            redirect: redirect.to_owned(),
            state,
            verifier,
            page,
        })
    }

    fn with_secret(&self) -> Option<Proof> {
        let known = |proof: &Proof| self.proofs.contains(proof);
        [Proof::Basic, Proof::Post].into_iter().find(known)
    }
}

impl SignIn {
    pub fn page(&self) -> &str {
        self.page.as_str()
    }

    pub fn state(&self) -> &str {
        &self.state
    }

    pub async fn finish(self, query: &str) -> Result<Grant, Fault> {
        if one(query, "state")?.as_deref() != Some(self.state.as_str()) {
            return Err(refused("the answer belongs to another sign-in"));
        }
        match one(query, "iss")? {
            Some(issuer) if issuer == self.server.issuer => {}
            None if !self.server.names_itself => {}
            _ => return Err(refused("the answer comes from another sign-in server")),
        }
        if let Some(error) = one(query, "error")? {
            return Err(Fault::Refused(shown(&error)));
        }
        let code = one(query, "code")?.ok_or_else(|| refused("the answer has no code"))?;
        let grant = Grant {
            url: self.server.url,
            reach: self.server.reach,
            resource: self.server.resource,
            token_url: self.server.token,
            client: self.client,
            scope: self.server.scope,
            access: String::new(),
            refresh: None,
            ends: None,
        };
        let fields = [
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &self.redirect),
            ("code_verifier", &self.verifier),
        ];
        let (status, reply) = grant.ask(&fields).await?;
        grant.with(status, &reply)
    }
}

impl Grant {
    pub fn address(&self) -> Address {
        Address {
            url: self.url.clone(),
            token: Some(self.access.clone()),
            reach: self.reach,
        }
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    pub fn ends(&self) -> Option<SystemTime> {
        self.ends
    }

    pub fn as_kept(&self) -> String {
        let access = self.refresh.is_none().then_some(&self.access);
        let ends = access.and(self.ends);
        let ends = ends.and_then(|ends| ends.duration_since(UNIX_EPOCH).ok());
        let parts = json!({
            "url": self.url,
            "here": self.reach == Reach::ThisComputer,
            "resource": self.resource,
            "token_url": self.token_url,
            "issuer": self.client.issuer,
            "client": self.client.id,
            "secret": self.client.secret,
            "proof": self.client.proof.name(),
            "scope": self.scope,
            "access": access,
            "refresh": self.refresh,
            "ends": ends.map(|since| since.as_secs()),
        });
        format!("{KEPT}{parts}")
    }

    pub fn from_kept(text: &str) -> Option<Self> {
        let parts: Value = serde_json::from_str(text.strip_prefix(KEPT)?).ok()?;
        let part = |name: &str| parts[name].as_str().map(str::to_owned);
        let access = part("access");
        let ends = match access {
            Some(_) => parts["ends"].as_u64().map(Duration::from_secs),
            None => Some(Duration::ZERO),
        };
        Some(Self {
            url: part("url")?,
            reach: match parts["here"].as_bool()? {
                true => Reach::ThisComputer,
                false => Reach::Public,
            },
            resource: part("resource")?,
            token_url: part("token_url")?,
            client: Client {
                issuer: part("issuer")?,
                id: part("client")?,
                secret: part("secret"),
                proof: Proof::of(parts["proof"].as_str()?)?,
            },
            scope: words(&parts["scope"]),
            access: access.unwrap_or_default(),
            refresh: part("refresh"),
            ends: match ends {
                Some(since) => Some(UNIX_EPOCH.checked_add(since)?),
                None => None,
            },
        })
    }

    pub async fn renew(&self) -> Result<Self, Fault> {
        let again = || Fault::SignInNeeded(Challenge::default());
        let refresh = self.refresh.as_deref().ok_or_else(again)?;
        let fields = [("grant_type", "refresh_token"), ("refresh_token", refresh)];
        let (status, reply) = self.ask(&fields).await?;
        if reply["error"] == "invalid_grant" {
            return Err(again());
        }
        self.clone().with(status, &reply)
    }

    async fn ask(&self, fields: &[(&str, &str)]) -> Result<(StatusCode, Value), Fault> {
        let (http, url) = open(&self.token_url, self.reach).await?;
        let mut ask = http.post(url).header(CONTENT_TYPE, FORM);
        let (authorization, body) = self.form(fields)?;
        if let Some(value) = authorization {
            ask = ask.header(AUTHORIZATION, value);
        }
        exchange(ask.body(body)).await
    }

    fn form(&self, fields: &[(&str, &str)]) -> Result<(Option<HeaderValue>, String), Fault> {
        let mut authorization = None;
        let mut form = Serializer::new(String::new());
        form.extend_pairs(fields)
            .append_pair("resource", &self.resource);
        let secret = self.client.secret.as_deref().unwrap_or_default();
        if self.client.proof == Proof::Basic {
            let encoded = |text: &str| byte_serialize(text.as_bytes()).collect::<String>();
            let pair = format!("{}:{}", encoded(&self.client.id), encoded(secret));
            let mut value = HeaderValue::from_str(&format!("Basic {}", STANDARD.encode(pair)))
                .map_err(|e| Fault::NotSent(e.to_string()))?;
            value.set_sensitive(true);
            authorization = Some(value);
        } else {
            form.append_pair("client_id", &self.client.id);
        }
        if self.client.proof == Proof::Post {
            form.append_pair("client_secret", secret);
        }
        Ok((authorization, form.finish()))
    }

    fn with(mut self, status: StatusCode, reply: &Value) -> Result<Self, Fault> {
        let text = |name: &str| reply[name].as_str().map(str::to_owned);
        if !status.is_success() && reply["error"] == "invalid_client" {
            return Err(Fault::ClientUnknown);
        }
        if !status.is_success() {
            return Err(not_given(status, reply));
        }
        if !text("token_type").is_some_and(|kind| kind.eq_ignore_ascii_case("bearer")) {
            return Err(refused("it gave a key of an unknown kind"));
        }
        self.access = text("access_token").ok_or_else(|| refused("it gave no key"))?;
        self.refresh = text("refresh_token").or(self.refresh);
        self.ends = reply["expires_in"]
            .as_u64()
            .and_then(|seconds| SystemTime::now().checked_add(Duration::from_secs(seconds)));
        if let Some(scope) = text("scope") {
            self.scope = scope.split_whitespace().map(str::to_owned).collect();
        }
        Ok(self)
    }
}

fn resource_places(url: &Url) -> Vec<String> {
    let root = format!(
        "{}/.well-known/oauth-protected-resource",
        url.origin().ascii_serialization()
    );
    match url.path().trim_end_matches('/') {
        "" => vec![root],
        path => vec![format!("{root}{path}"), root],
    }
}

fn issuer_url(issuer: &str, reach: Reach) -> Result<Url, Fault> {
    if issuer.contains(['?', '#']) {
        return Err(refused("its sign-in server has no usable address"));
    }
    web::checked(issuer, reach)
}

fn issuer_places(url: &Url) -> Vec<String> {
    let root = format!("{}/.well-known", url.origin().ascii_serialization());
    let path = url.path().trim_end_matches('/');
    let mut places = vec![
        format!("{root}/oauth-authorization-server{path}"),
        format!("{root}/openid-configuration{path}"),
    ];
    if !path.is_empty() {
        let own = url.origin().ascii_serialization();
        places.push(format!("{own}{path}/.well-known/openid-configuration"));
    }
    places
}

fn covers(resource: &str, url: &Url) -> bool {
    let Ok(resource) = Url::parse(resource) else {
        return false;
    };
    let within = url
        .path()
        .strip_prefix(resource.path().trim_end_matches('/'))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    let same_query = resource.query().is_none() || resource.query() == url.query();
    resource.origin() == url.origin() && within && same_query && resource.fragment().is_none()
}

async fn first(
    places: &[String],
    reach: Reach,
    fits: impl Fn(&Value) -> bool,
) -> Result<Value, Fault> {
    let mut fault = refused("it does not say where to sign in");
    for place in places {
        let found = async {
            let (http, url) = open(place, reach).await?;
            exchange(http.get(url)).await
        };
        match found.await {
            Ok((status, about)) if status.is_success() && fits(&about) => return Ok(about),
            Ok((status, _)) if status.is_success() => {
                fault = refused("its sign-in describes another server");
            }
            Ok(_) => {}
            Err(other) => fault = other,
        }
    }
    Err(fault)
}

async fn open(address: &str, reach: Reach) -> Result<(Http, Url), Fault> {
    let near = web::reach(address, reach, LIMIT).await;
    let (http, url) = match near {
        Err(_) if reach == Reach::ThisComputer => web::reach(address, Reach::Public, LIMIT).await?,
        near => near?,
    };
    let http = http.build().map_err(|e| Fault::NotSent(e.to_string()))?;
    Ok((http, url))
}

async fn exchange(ask: reqwest::RequestBuilder) -> Result<(StatusCode, Value), Fault> {
    let whole = async {
        let response = ask.header(ACCEPT, "application/json").send().await;
        let response = response.map_err(web::unsent)?;
        let status = response.status();
        let body = web::body(response, MAX_BYTES).await?;
        Ok((status, serde_json::from_slice(&body).unwrap_or_default()))
    };
    timeout(LIMIT, whole).await.unwrap_or_else(|_| Err(late()))
}

fn one(query: &str, name: &str) -> Result<Option<String>, Fault> {
    let mut found = parse(query.as_bytes()).filter(|(key, _)| key == name);
    let value = found.next().map(|(_, value)| value.into_owned());
    match found.next() {
        Some(_) => Err(refused("the answer says something twice")),
        None => Ok(value),
    }
}

fn words(list: &Value) -> BTreeSet<String> {
    let words = list.as_array().into_iter().flatten();
    words.filter_map(Value::as_str).map(str::to_owned).collect()
}

fn joined(scope: &BTreeSet<String>) -> String {
    scope
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" ")
}

fn random() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn hashed(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
}

fn not_given(status: StatusCode, reply: &Value) -> Fault {
    match reply["error"].as_str() {
        Some(error) => Fault::Refused(shown(error)),
        None if status.is_server_error() => Fault::Unknown(status.to_string()),
        None => Fault::Refused(status.to_string()),
    }
}

fn late() -> Fault {
    Fault::Unknown("the sign-in did not answer in time".into())
}

fn refused(why: &str) -> Fault {
    Fault::Refused(why.into())
}
