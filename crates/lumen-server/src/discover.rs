use std::time::Duration;

use reqwest::{Client, Response, redirect::Policy};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub const KNOWN: [(&str, u16); 6] = [
    ("Ollama", 11434),
    ("LM Studio", 1234),
    ("llama.cpp or LocalAI", 8080),
    ("vLLM", 8000),
    ("Jan", 1337),
    ("GPT4All", 4891),
];

const PATIENCE: Duration = Duration::from_secs(2);
const LARGEST_LISTING: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct LocalServer {
    pub name: String,
    pub base_url: String,
    pub models: Vec<String>,
}

#[derive(Deserialize)]
struct Listing {
    data: Vec<Model>,
}

#[derive(Deserialize)]
struct Model {
    id: String,
    #[serde(default)]
    owned_by: Option<String>,
}

pub async fn discover(places: &[(&str, u16)]) -> Vec<LocalServer> {
    let Ok(client) = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(PATIENCE)
        .build()
    else {
        return Vec::new();
    };
    let asked = places.iter().map(|&(name, port)| ask(&client, name, port));
    futures::future::join_all(asked)
        .await
        .into_iter()
        .flatten()
        .collect()
}

async fn ask(client: &Client, name: &str, port: u16) -> Option<LocalServer> {
    let base_url = format!("http://127.0.0.1:{port}/v1");
    let response = client.get(format!("{base_url}/models")).send().await.ok()?;
    let mut models = listing(response).await?.data;
    models.retain(|m| m.owned_by.as_deref() != Some("lumen"));
    (!models.is_empty()).then(|| LocalServer {
        name: name.into(),
        base_url,
        models: models.into_iter().map(|m| m.id).collect(),
    })
}

async fn listing(mut response: Response) -> Option<Listing> {
    if !response.status().is_success() {
        return None;
    }
    let mut body = Vec::new();
    while let Some(part) = response.chunk().await.ok()? {
        body.extend_from_slice(&part);
        if body.len() > LARGEST_LISTING {
            return None;
        }
    }
    serde_json::from_slice(&body).ok()
}
