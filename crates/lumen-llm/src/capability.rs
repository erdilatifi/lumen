use std::fmt;
use std::time::Duration;

use futures::StreamExt;
use reqwest::header::{CONTENT_TYPE, TRANSFER_ENCODING};
use reqwest::{Response, StatusCode, Version};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::timeout;

use crate::catalogue::CatalogueEntry;
use crate::client::{
    ChatRequest, Message, ProviderConfig, REPLY_TOO_LARGE, client_error, http_builder, lines,
};
use crate::content::{Content, Part, ToolChoice, ToolDef, Tools, Turn};
use crate::decode::Decoder;
use crate::wire::{CUT_AT_LIMIT, ProviderKind};

const LONGEST_WAIT_SECS: u64 = 30;
const ANSWER_TOKENS: u32 = 256;
const LARGEST_BODY: usize = 8 << 20;
const TOOL: &str = "report_word";
const WORD: &str = "ready";
const PICTURED_NUMBER: &str = "83";
const PICTURE: &str = include_str!("capability/eighty-three.png.base64");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ability {
    Works,
    DoesNotWork,
    NotKnown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    WrongKey,
    NoPermission,
    UnknownModel,
    NoCredit,
    RateLimited,
    NotReachable,
    TooSlow,
    ServerTrouble,
    Refused,
    BrokenStream,
    NoAnswer,
}

impl Problem {
    pub fn may_pass(self) -> bool {
        matches!(
            self,
            Self::RateLimited | Self::NotReachable | Self::TooSlow | Self::ServerTrouble
        )
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::WrongKey => {
                "The provider did not accept this key. Check that it is complete and still active."
            }
            Self::NoPermission => {
                "This key is not allowed to use this model. Check its permissions in your provider account."
            }
            Self::UnknownModel => {
                "The provider does not know this model. Check the model name and the address."
            }
            Self::NoCredit => {
                "Your provider account has no credit left or has reached its spending limit."
            }
            Self::RateLimited => {
                "The provider is getting too many requests from this account. Wait a few minutes and test again."
            }
            Self::NotReachable => {
                "The model server could not be reached. Check the address and your connection, then test again."
            }
            Self::TooSlow => "The model did not answer in time. Test again in a moment.",
            Self::ServerTrouble => {
                "The provider has a problem right now. Test again in a few minutes."
            }
            Self::Refused => {
                "The provider refused a simple test message, so this model cannot be used here."
            }
            Self::BrokenStream => {
                "The server does not send answers piece by piece in a form Lumen can read."
            }
            Self::NoAnswer => {
                "The model did not finish its short test answer, so the test could not tell what works."
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitSource {
    Provider,
    Catalogue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LongestInput {
    pub tokens: u64,
    pub source: LimitSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelAbilities {
    pub provider: String,
    pub model: String,
    pub text: Ability,
    pub streaming: Ability,
    pub tools: Ability,
    pub images: Ability,
    pub longest_input: Option<LongestInput>,
    pub problem: Option<Problem>,
}

impl ModelAbilities {
    pub fn can_answer(&self) -> bool {
        self.text == Ability::Works && self.streaming == Ability::Works
    }
}

pub async fn test_abilities(
    config: &ProviderConfig,
    key: Option<&str>,
    listed: Option<&CatalogueEntry>,
) -> lumen_core::Result<ModelAbilities> {
    let local = config.is_local();
    let builder = http_builder(local);
    let http = if local { builder.no_proxy() } else { builder }
        .build()
        .map_err(client_error)?;
    Ok(probe_abilities(&http, config, key, listed).await)
}

pub(crate) async fn probe_abilities(
    http: &reqwest::Client,
    config: &ProviderConfig,
    key: Option<&str>,
    listed: Option<&CatalogueEntry>,
) -> ModelAbilities {
    let probe = Probe { http, config, key };
    let mut found = ModelAbilities {
        provider: config.name.clone(),
        model: config.model.clone(),
        text: Ability::NotKnown,
        streaming: Ability::NotKnown,
        tools: Ability::NotKnown,
        images: Ability::NotKnown,
        longest_input: None,
        problem: None,
    };
    probe.run(&mut found).await;
    if found.longest_input.is_none() {
        found.longest_input = listed.map(|entry| LongestInput {
            tokens: entry.longest_input_tokens,
            source: LimitSource::Catalogue,
        });
    }
    found
}

struct Probe<'a> {
    http: &'a reqwest::Client,
    config: &'a ProviderConfig,
    key: Option<&'a str>,
}

struct Reply {
    text: String,
    end: End,
}

enum End {
    Complete(Turn),
    CutAtLimit,
    Unfinished,
    Lost(Problem),
}

impl Reply {
    fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    fn says_nothing(&self) -> bool {
        let called = matches!(&self.end, End::Complete(turn) if turn.calls().next().is_some());
        self.is_blank() && !called
    }

    fn calls_the_tool(&self) -> bool {
        let End::Complete(turn) = &self.end else {
            return false;
        };
        turn.calls()
            .any(|call| call.name == TOOL && call.input().is_some_and(|i| i["word"].is_string()))
    }
}

impl Probe<'_> {
    async fn run(&self, found: &mut ModelAbilities) {
        let first = self
            .ask("Reply with the word ready.".into(), &Tools::default())
            .await;
        judge_text(first, found);
        if found.streaming != Ability::Works {
            return;
        }
        let tested = async {
            let reply = self
                .ask(
                    format!("Call the {TOOL} tool with the word {WORD}.").into(),
                    &test_tool(),
                )
                .await;
            found.tools = judge_extra(reply, Reply::calls_the_tool)?;
            let reply = self.ask(picture_question(), &Tools::default()).await;
            found.images = judge_extra(reply, |r| r.text.contains(PICTURED_NUMBER))?;
            Ok(())
        }
        .await;
        if let Err(problem) = tested {
            found.problem = Some(problem);
        }
        found.longest_input = timeout(self.patience(), self.reported_limit())
            .await
            .ok()
            .flatten()
            .map(|tokens| LongestInput {
                tokens,
                source: LimitSource::Provider,
            });
    }

    fn patience(&self) -> Duration {
        Duration::from_secs(self.config.timeout_secs.min(LONGEST_WAIT_SECS))
    }

    async fn ask(&self, content: Content, tools: &Tools) -> Result<Reply, Problem> {
        timeout(self.patience(), self.exchange(content, tools))
            .await
            .unwrap_or(Err(Problem::TooSlow))
    }

    async fn exchange(&self, content: Content, tools: &Tools) -> Result<Reply, Problem> {
        let ProviderConfig { kind, model, .. } = self.config;
        let request = ChatRequest {
            messages: vec![Message {
                role: "user".into(),
                content,
            }],
            model: None,
            max_tokens: ANSWER_TOKENS,
            temperature: 0.0,
        };
        let body = kind
            .turn_body(model, &request, tools)
            .map(|body| self.config.fitted(body))
            .map_err(|_| Problem::Refused)?;
        let url = kind.url(self.config, model);
        let response = kind
            .authorize(self.http.post(&url).json(&body), self.key)
            .send()
            .await
            .map_err(|error| unsent(&error, &url))?;
        if is_web_page(&response) {
            return Err(Problem::NotReachable);
        }
        let status = response.status();
        if !status.is_success() {
            let body = read_body(response).await.unwrap_or_default();
            return Err(refusal(status, &String::from_utf8_lossy(&body)));
        }
        Ok(read_reply(*kind, response).await)
    }

    async fn reported_limit(&self) -> Option<u64> {
        let ProviderConfig { kind, model, .. } = self.config;
        let base = self.config.base_url.trim_end_matches('/');
        let url = match kind {
            ProviderKind::Openai => format!("{base}/models"),
            ProviderKind::Anthropic | ProviderKind::Gemini => format!("{base}/models/{model}"),
            ProviderKind::Ollama => format!("{base}/api/ps"),
            ProviderKind::Azure => return None,
        };
        let response = kind
            .authorize(self.http.get(url), self.key)
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        let answer = serde_json::from_slice(&read_body(response).await?).ok()?;
        limit_in(*kind, model, &answer).filter(|tokens| *tokens > 0)
    }
}

fn judge_text(reply: Result<Reply, Problem>, found: &mut ModelAbilities) {
    let reply = match reply {
        Ok(reply) => reply,
        Err(problem) => {
            if problem == Problem::Refused {
                found.text = Ability::DoesNotWork;
            }
            found.problem = Some(problem);
            return;
        }
    };
    if !reply.is_blank() {
        found.text = Ability::Works;
    }
    (found.streaming, found.problem) = match reply.end {
        End::Complete(_) | End::CutAtLimit => (
            Ability::Works,
            reply.is_blank().then_some(Problem::NoAnswer),
        ),
        End::Unfinished => (Ability::DoesNotWork, Some(Problem::BrokenStream)),
        End::Lost(problem) => (Ability::NotKnown, Some(problem)),
    };
}

fn judge_extra(
    reply: Result<Reply, Problem>,
    passes: impl Fn(&Reply) -> bool,
) -> Result<Ability, Problem> {
    match reply {
        Ok(reply) if passes(&reply) => Ok(Ability::Works),
        Ok(reply) => match reply.end {
            End::Complete(_) if reply.says_nothing() => Ok(Ability::NotKnown),
            End::Complete(_) | End::Unfinished => Ok(Ability::DoesNotWork),
            End::CutAtLimit | End::Lost(Problem::Refused) => Ok(Ability::NotKnown),
            End::Lost(problem) => Err(problem),
        },
        Err(Problem::Refused | Problem::UnknownModel) => Ok(Ability::DoesNotWork),
        Err(problem) => Err(problem),
    }
}

async fn read_reply(kind: ProviderKind, response: Response) -> Reply {
    let marks_its_end = marks_its_end(&response);
    let mut decoder = Decoder::new(kind);
    let mut text = String::new();
    let mut lines = lines(response.bytes_stream(), LARGEST_BODY, ());
    while !decoder.closed()
        && let Some(line) = lines.next().await
    {
        let line = match line {
            Ok(line) => line,
            Err(lumen_core::Error::Upstream(why)) if why == REPLY_TOO_LARGE => {
                let end = End::Unfinished;
                return Reply { text, end };
            }
            Err(_) => {
                let end = End::Lost(Problem::NotReachable);
                return Reply { text, end };
            }
        };
        match decoder.line(&line) {
            Ok(piece) => text.extend(piece),
            Err(message) => {
                let end = if message == CUT_AT_LIMIT {
                    End::CutAtLimit
                } else if kind.declined(&line) {
                    End::Lost(Problem::Refused)
                } else {
                    End::Lost(named_problem(&line).unwrap_or(Problem::ServerTrouble))
                };
                return Reply { text, end };
            }
        }
    }
    let end = match decoder.finish() {
        Some(turn) => End::Complete(turn),
        None if marks_its_end => End::Unfinished,
        None => End::Lost(Problem::NotReachable),
    };
    Reply { text, end }
}

fn marks_its_end(response: &Response) -> bool {
    response.version() > Version::HTTP_11
        || response.content_length().is_some()
        || response.headers().contains_key(TRANSFER_ENCODING)
}

fn is_web_page(response: &Response) -> bool {
    response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
        .is_some_and(|kind| kind.starts_with("text/html"))
}

pub(crate) async fn read_body(mut response: Response) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(part) = response.chunk().await.ok()? {
        body.extend_from_slice(&part);
        if body.len() > LARGEST_BODY {
            return None;
        }
    }
    Some(body)
}

pub(crate) fn unsent(error: &reqwest::Error, url: &str) -> Problem {
    if error.is_builder() && url::Url::parse(url).is_ok() {
        Problem::WrongKey
    } else {
        Problem::NotReachable
    }
}

pub(crate) fn refusal(status: StatusCode, body: &str) -> Problem {
    if status.is_redirection() || status == StatusCode::PROXY_AUTHENTICATION_REQUIRED {
        return Problem::NotReachable;
    }
    if status.is_server_error() {
        return Problem::ServerTrouble;
    }
    if let Some(problem) = named_problem(body) {
        return problem;
    }
    match status.as_u16() {
        401 => Problem::WrongKey,
        402 => Problem::NoCredit,
        403 => Problem::NoPermission,
        404 => Problem::UnknownModel,
        408 => Problem::TooSlow,
        409 | 425 => Problem::ServerTrouble,
        429 => Problem::RateLimited,
        _ => Problem::Refused,
    }
}

fn named_problem(body: &str) -> Option<Problem> {
    let body = body.to_lowercase();
    [
        ("insufficient_quota", Problem::NoCredit),
        ("credit balance is too low", Problem::NoCredit),
        ("enforced_spend_limit_reached", Problem::NoCredit),
        ("you have reached your specified", Problem::NoCredit),
        ("api_key_invalid", Problem::WrongKey),
        ("rate_limit_error", Problem::RateLimited),
        ("rate_limit_exceeded", Problem::RateLimited),
        ("not a valid model id", Problem::UnknownModel),
    ]
    .into_iter()
    .find_map(|(mark, problem)| body.contains(mark).then_some(problem))
}

fn limit_in(kind: ProviderKind, model: &str, answer: &Value) -> Option<u64> {
    let named = |list: &'static str, name: &'static str| {
        answer[list]
            .as_array()?
            .iter()
            .find(|m| m[name] == model || m[name] == format!("{model}:latest"))
    };
    match kind {
        ProviderKind::Openai => {
            let listed = named("data", "id")?;
            ["context_window", "context_length", "max_model_len"]
                .iter()
                .find_map(|field| listed[*field].as_u64())
        }
        ProviderKind::Anthropic => answer["max_input_tokens"].as_u64(),
        ProviderKind::Gemini => answer["inputTokenLimit"].as_u64(),
        ProviderKind::Ollama => named("models", "name")?["context_length"].as_u64(),
        ProviderKind::Azure => None,
    }
}

fn test_tool() -> Tools {
    Tools {
        defs: vec![ToolDef {
            name: TOOL.into(),
            description: "Reports one word.".into(),
            parameters: json!({
                "type": "object",
                "properties": {"word": {"type": "string"}},
                "required": ["word"],
            }),
        }],
        choice: ToolChoice::Auto,
    }
}

fn picture_question() -> Content {
    Content::Parts(vec![
        Part::Image {
            media_type: "image/png".into(),
            data: PICTURE.into(),
        },
        Part::Text {
            text: "Which two-digit number does this picture show? Reply with the number only."
                .into(),
        },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_request_waits_longer_than_thirty_seconds() {
        for (asked, waits) in [(3, 3), (900, 30)] {
            let config: ProviderConfig = serde_json::from_value(json!({
                "name": "p",
                "base_url": "http://127.0.0.1:1",
                "model": "m",
                "timeout_secs": asked,
            }))
            .unwrap();
            let probe = Probe {
                http: &reqwest::Client::new(),
                config: &config,
                key: None,
            };
            assert_eq!(probe.patience(), Duration::from_secs(waits));
        }
    }
}
