mod responses;

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use lumen_core::{Error, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::{Url, form_urlencoded};
use zeroize::Zeroizing;

pub use responses::{PlanModel, Purpose};

pub const OFFERED: bool = false;

const CALLBACK_PATH: &str = "/auth/callback";
const REGISTRATION_CLIENT: &str = "dynamic_agent_client";
const AGENT_NAME: &str = "Lumen";
const PLAN_USAGE: &str = "chatgpt.tokens.use.direct";
const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const RENEW_BEFORE_SECS: u64 = 60;
const LONGEST_REQUEST_LINE: usize = 8192;
const LOGIN_OVER: [&str; 6] = [
    "invalid_grant",
    "invalid_refresh_token",
    "token_expired",
    "refresh_token_expired",
    "refresh_token_invalidated",
    "refresh_token_reused",
];

#[derive(Debug, Clone)]
pub struct Endpoints {
    pub issuer: String,
    pub authorize: String,
    pub token: String,
    pub revoke: String,
    pub resource: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            issuer: "https://auth.openai.com".into(),
            authorize: "https://auth.openai.com/api/accounts/authorize".into(),
            token: "https://auth.openai.com/api/accounts/oauth/token".into(),
            revoke: "https://auth.openai.com/api/accounts/oauth/revoke".into(),
            resource: "https://api.openai.com/v1".into(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Failure {
    #[error("the sign-in was declined")]
    Denied,
    #[error("the sign-in has ended; sign in again")]
    Expired,
    #[error("the sign-in answer was refused: {0}")]
    Refused(&'static str),
    #[error("OpenAI could not be reached: {0}")]
    Unreachable(String),
    #[error("a ChatGPT sign-in is not used for {0}")]
    NotFor(&'static str),
    #[error("this sign-in does not include use of your plan")]
    NoPlanUsage,
    #[error("the usage limit of your plan is reached: https://chatgpt.com/settings/usage")]
    UsageLimit,
    #[error("the answer was cut short")]
    CutShort,
}

pub struct Pending {
    pub url: String,
    client_id: Option<String>,
    redirect_uri: String,
    state: String,
    nonce: String,
    verifier: Zeroizing<String>,
}

pub struct Tokens {
    pub client_id: String,
    pub access: Zeroizing<String>,
    pub refresh: Zeroizing<String>,
    pub expires_at: u64,
    pub plan_usage: bool,
}

pub struct SignIn {
    endpoints: Endpoints,
    http: reqwest::Client,
}

fn random() -> Result<Zeroizing<String>> {
    let mut bytes = Zeroizing::new([0u8; 32]);
    getrandom::fill(bytes.as_mut())
        .map_err(|e| Error::Config(format!("no random numbers: {e}")))?;
    Ok(Zeroizing::new(URL_SAFE_NO_PAD.encode(bytes.as_ref())))
}

impl SignIn {
    pub fn new(endpoints: Endpoints) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| Error::Config(e.to_string()))?;
        Ok(Self { endpoints, http })
    }

    pub fn begin(&self, host_id: &str, client_id: Option<&str>, port: u16) -> Result<Pending> {
        let (state, nonce, verifier) = (random()?, random()?, random()?);
        let redirect_uri = format!("http://127.0.0.1:{port}{CALLBACK_PATH}");
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url =
            Url::parse(&self.endpoints.authorize).map_err(|e| Error::Config(e.to_string()))?;
        {
            let mut query = url.query_pairs_mut();
            query.append_pair("client_id", client_id.unwrap_or(REGISTRATION_CLIENT));
            if client_id.is_none() {
                query.append_pair("agent_name_hint", AGENT_NAME);
            }
            query
                .append_pair("ext_agent_host_id", host_id)
                .append_pair("response_type", "code")
                .append_pair("redirect_uri", &redirect_uri)
                .append_pair("scope", SCOPES)
                .append_pair("resource", &self.endpoints.resource)
                .append_pair("state", &state)
                .append_pair("nonce", &nonce)
                .append_pair("code_challenge_method", "S256")
                .append_pair("code_challenge", &challenge);
        }
        Ok(Pending {
            url: url.into(),
            client_id: client_id.map(str::to_owned),
            redirect_uri,
            state: state.to_string(),
            nonce: nonce.to_string(),
            verifier,
        })
    }

    pub async fn finish(
        &self,
        pending: Pending,
        query: &str,
        now: u64,
    ) -> std::result::Result<Tokens, Failure> {
        let answer = |name: &str| {
            form_urlencoded::parse(query.as_bytes())
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.into_owned())
        };
        if answer("state").as_deref() != Some(pending.state.as_str()) {
            return Err(Failure::Refused("it does not belong to this attempt"));
        }
        if answer("iss").is_some_and(|issuer| issuer != self.endpoints.issuer) {
            return Err(Failure::Refused("another issuer sent it"));
        }
        match answer("error").as_deref() {
            Some("access_denied") => return Err(Failure::Denied),
            Some(_) => return Err(Failure::Refused("OpenAI reported an error")),
            None => {}
        }
        let client_id = match (pending.client_id, answer("client_id")) {
            (Some(known), Some(sent)) if known != sent => {
                return Err(Failure::Refused("it names another client"));
            }
            (Some(known), _) => known,
            (None, Some(issued)) if issued != REGISTRATION_CLIENT => issued,
            (None, _) => return Err(Failure::Refused("the registration is incomplete")),
        };
        let code = answer("code").ok_or(Failure::Refused("it carries no code"))?;
        let response = self
            .post(
                &self.endpoints.token,
                &[
                    ("grant_type", "authorization_code"),
                    ("client_id", &client_id),
                    ("code", &code),
                    ("code_verifier", &pending.verifier),
                    ("redirect_uri", &pending.redirect_uri),
                    ("resource", &self.endpoints.resource),
                ],
            )
            .await?;
        let identity = response["id_token"]
            .as_str()
            .and_then(claims)
            .ok_or(Failure::Refused("it has no readable identity"))?;
        let audience = &identity["aud"];
        let meant_for_us = audience == client_id.as_str()
            || audience
                .as_array()
                .is_some_and(|all| all.iter().any(|one| one == client_id.as_str()));
        if identity["iss"] != self.endpoints.issuer.as_str()
            || !meant_for_us
            || identity["nonce"] != pending.nonce.as_str()
            || identity["exp"].as_u64().is_none_or(|end| end <= now)
        {
            return Err(Failure::Refused("the identity does not fit this attempt"));
        }
        let plan_usage = grants_plan_usage(&response).unwrap_or(false);
        tokens(client_id, &response, plan_usage, now)
    }

    pub async fn renew(&self, held: &mut Tokens, now: u64) -> std::result::Result<(), Failure> {
        if now + RENEW_BEFORE_SECS < held.expires_at {
            return Ok(());
        }
        let response = self
            .post(
                &self.endpoints.token,
                &[
                    ("grant_type", "refresh_token"),
                    ("client_id", &held.client_id),
                    ("refresh_token", &held.refresh),
                    ("resource", &self.endpoints.resource),
                ],
            )
            .await?;
        let plan_usage = grants_plan_usage(&response).unwrap_or(held.plan_usage);
        *held = tokens(held.client_id.clone(), &response, plan_usage, now)?;
        Ok(())
    }

    pub async fn sign_out(&self, held: &Tokens) -> std::result::Result<(), Failure> {
        let response = self
            .send(
                &self.endpoints.revoke,
                &[
                    ("token", &held.refresh),
                    ("token_type_hint", "refresh_token"),
                    ("client_id", &held.client_id),
                ],
            )
            .await?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(Failure::Unreachable(format!("HTTP {}", response.status())))
        }
    }

    async fn send(
        &self,
        url: &str,
        fields: &[(&str, &str)],
    ) -> std::result::Result<reqwest::Response, Failure> {
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields)
            .finish();
        self.http
            .post(url)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|e| Failure::Unreachable(e.without_url().to_string()))
    }

    async fn post(
        &self,
        url: &str,
        fields: &[(&str, &str)],
    ) -> std::result::Result<Value, Failure> {
        let response = self.send(url, fields).await?;
        let status = response.status();
        let body: Value = response.json().await.unwrap_or_default();
        if status.is_success() {
            return Ok(body);
        }
        let error = &body["error"];
        let code = error.as_str().or_else(|| error["code"].as_str());
        if code.is_some_and(|code| LOGIN_OVER.contains(&code)) {
            Err(Failure::Expired)
        } else {
            Err(Failure::Unreachable(format!("HTTP {status}")))
        }
    }
}

fn claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).ok()?).ok()
}

fn grants_plan_usage(response: &Value) -> Option<bool> {
    let scope = response["scope"].as_str()?;
    Some(scope.split(' ').any(|one| one == PLAN_USAGE))
}

fn tokens(
    client_id: String,
    response: &Value,
    plan_usage: bool,
    now: u64,
) -> std::result::Result<Tokens, Failure> {
    let text = |name: &str| {
        response[name]
            .as_str()
            .map(|t| Zeroizing::new(t.to_owned()))
    };
    let (Some(access), Some(refresh), Some(lasts)) = (
        text("access_token"),
        text("refresh_token"),
        response["expires_in"].as_u64(),
    ) else {
        return Err(Failure::Refused("tokens are missing from it"));
    };
    Ok(Tokens {
        client_id,
        access,
        refresh,
        expires_at: now.saturating_add(lasts),
        plan_usage,
    })
}

impl Tokens {
    pub fn to_keep(&self) -> Zeroizing<String> {
        Zeroizing::new(
            serde_json::json!({
                "client_id": self.client_id,
                "refresh": self.refresh.as_str(),
                "plan_usage": self.plan_usage,
            })
            .to_string(),
        )
    }

    pub fn from_kept(kept: &str) -> Option<Self> {
        let kept: Value = serde_json::from_str(kept).ok()?;
        let text = |name: &str| kept[name].as_str().map(str::to_owned);
        Some(Self {
            client_id: text("client_id")?,
            access: Zeroizing::default(),
            refresh: Zeroizing::new(text("refresh")?),
            expires_at: 0,
            plan_usage: kept["plan_usage"].as_bool()?,
        })
    }
}

pub async fn callback_query(listener: &TcpListener) -> Result<String> {
    loop {
        let (mut socket, _) = listener.accept().await?;
        let mut head = Vec::new();
        let mut part = [0u8; 1024];
        while !head.contains(&b'\n') && head.len() < LONGEST_REQUEST_LINE {
            let read = socket.read(&mut part).await?;
            if read == 0 {
                break;
            }
            head.extend_from_slice(&part[..read]);
        }
        let line = String::from_utf8_lossy(&head);
        let query = line
            .split_whitespace()
            .nth(1)
            .and_then(|target| target.strip_prefix(CALLBACK_PATH))
            .and_then(|rest| rest.strip_prefix('?'))
            .map(str::to_owned);
        let (status, text) = match query {
            Some(_) => ("200 OK", "You can close this window and return to Lumen."),
            None => ("404 Not Found", "Not found."),
        };
        let reply = format!(
            "HTTP/1.1 {status}\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
            text.len()
        );
        socket.write_all(reply.as_bytes()).await?;
        if let Some(query) = query {
            return Ok(query);
        }
    }
}
