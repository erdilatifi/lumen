use std::time::Duration;

use serde_json::{Value, json};

use super::{Failure, SignIn, Tokens};
use crate::client::Message;

const LONGEST_ANSWER_TIME: Duration = Duration::from_secs(600);
const LONGEST_EVENT: usize = 4 * 1024 * 1024;
const USAGE_LIMIT: &str = "subscription_sharing_usage_limit_exceeded";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Chat,
    OwnApi,
    Background { consented: bool },
}

#[derive(Debug, PartialEq, Eq)]
pub struct PlanModel {
    pub slug: String,
    pub name: String,
}

fn may_use(held: &Tokens, purpose: Purpose) -> Result<(), Failure> {
    match purpose {
        Purpose::OwnApi => Err(Failure::NotFor("Lumen's own API")),
        Purpose::Background { consented: false } => {
            Err(Failure::NotFor("background work without your consent"))
        }
        _ if !held.plan_usage => Err(Failure::NoPlanUsage),
        _ => Ok(()),
    }
}

fn body(model: &str, messages: &[Message]) -> Value {
    let (system, turns): (Vec<&Message>, Vec<&Message>) =
        messages.iter().partition(|m| m.role == "system");
    let instructions: Vec<_> = system.iter().map(|m| m.content.text()).collect();
    let input: Vec<Value> = turns
        .iter()
        .map(|m| json!({"role": m.role, "content": m.content.text()}))
        .collect();
    let mut body = json!({"model": model, "input": input, "store": false, "stream": true});
    if !instructions.is_empty() {
        body["instructions"] = json!(instructions.join("\n\n"));
    }
    body
}

fn failure(code: Option<&str>, otherwise: String) -> Failure {
    if code == Some(USAGE_LIMIT) {
        Failure::UsageLimit
    } else {
        Failure::Unreachable(otherwise)
    }
}

async fn accepted(response: reqwest::Response) -> Result<reqwest::Response, Failure> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(Failure::Expired);
    }
    let body: Value = response.json().await.unwrap_or_default();
    Err(failure(
        body["error"]["code"].as_str(),
        format!("HTTP {status}"),
    ))
}

fn read(
    line: &str,
    answer: &mut String,
    on_text: &mut dyn FnMut(&str),
) -> Option<Result<(), Failure>> {
    let event: Value = serde_json::from_str(line.strip_prefix("data:")?.trim()).ok()?;
    match event["type"].as_str()? {
        "response.output_text.delta" => {
            let text = event["delta"].as_str()?;
            answer.push_str(text);
            on_text(text);
            None
        }
        "response.completed" => Some(Ok(())),
        "response.incomplete" => Some(Err(Failure::CutShort)),
        "response.failed" => {
            let error = &event["response"]["error"];
            Some(Err(failure(
                error["code"].as_str(),
                "the answer failed".into(),
            )))
        }
        "error" => Some(Err(failure(
            event["code"].as_str(),
            "the answer failed".into(),
        ))),
        _ => None,
    }
}

fn unreachable(error: reqwest::Error) -> Failure {
    Failure::Unreachable(error.without_url().to_string())
}

impl SignIn {
    pub async fn models(&self, held: &Tokens, purpose: Purpose) -> Result<Vec<PlanModel>, Failure> {
        may_use(held, purpose)?;
        let response = self
            .http
            .get(format!("{}/models", self.endpoints.resource))
            .bearer_auth(held.access.as_str())
            .send()
            .await
            .map_err(unreachable)?;
        let body: Value = accepted(response)
            .await?
            .json()
            .await
            .map_err(unreachable)?;
        let listed = body["models"].as_array().into_iter().flatten();
        Ok(listed
            .filter(|m| m["visibility"] == "list")
            .filter_map(|m| {
                let slug = m["slug"].as_str()?.to_owned();
                let name = m["display_name"].as_str().unwrap_or(&slug).to_owned();
                Some(PlanModel { slug, name })
            })
            .collect())
    }

    pub async fn ask(
        &self,
        held: &Tokens,
        purpose: Purpose,
        model: &str,
        messages: &[Message],
        on_text: &mut (dyn FnMut(&str) + Send),
    ) -> Result<String, Failure> {
        may_use(held, purpose)?;
        let response = self
            .http
            .post(format!("{}/responses", self.endpoints.resource))
            .timeout(LONGEST_ANSWER_TIME)
            .bearer_auth(held.access.as_str())
            .header("content-type", "application/json")
            .body(body(model, messages).to_string())
            .send()
            .await
            .map_err(unreachable)?;
        let mut response = accepted(response).await?;
        let mut waiting = Vec::new();
        let mut answer = String::new();
        while let Some(part) = response.chunk().await.map_err(unreachable)? {
            waiting.extend_from_slice(&part);
            while let Some(end) = waiting.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = waiting.drain(..=end).collect();
                if let Some(ended) = read(&String::from_utf8_lossy(&line), &mut answer, on_text) {
                    return ended.map(|()| answer);
                }
            }
            if waiting.len() > LONGEST_EVENT {
                return Err(Failure::Refused("one event is too long"));
            }
        }
        Err(Failure::Unreachable("the answer was interrupted".into()))
    }
}
