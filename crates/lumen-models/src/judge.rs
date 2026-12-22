use std::path::Path;
use std::sync::{Arc, OnceLock};

use lumen_core::traits::{Tuning, Verifier};
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result};
use lumen_llm::{ChatRequest, LlmClient, Message, ProviderConfig};
use serde::Deserialize;

pub const RECORD: &str = "judge.json";
const PASSAGES_PER_CALL: usize = 8;
const MAX_TOKENS: u32 = 200;

pub const SYSTEM: &str = "You check whether a claim is supported by evidence. For each numbered passage, \
give a score from 0 to 100 for how certain you are that the passage on its own supports every part of the \
claim: 100 when it states or directly implies all of it, 0 when it contradicts the claim or leaves any part \
unsupported. Use only the passage, not outside knowledge. Answer with JSON only, in the form \
{\"scores\": [score for passage 1, score for passage 2, ...]}.";

fn default_supported() -> f32 {
    0.5
}

fn default_partial() -> f32 {
    0.2
}

fn default_margin() -> f32 {
    0.05
}

#[derive(Debug, Clone, Deserialize)]
pub struct JudgeRecord {
    pub name: String,
    pub provider: ProviderConfig,
    #[serde(default = "default_supported")]
    pub supported: f32,
    #[serde(default = "default_partial")]
    pub partial: f32,
    #[serde(default = "default_margin")]
    pub margin: f32,
}

impl JudgeRecord {
    pub fn parse(text: &str) -> Result<Self> {
        let record: Self =
            serde_json::from_str(text).map_err(|e| Error::Config(format!("{RECORD}: {e}")))?;
        if !(0.0..=1.0).contains(&record.partial)
            || !(record.partial..=1.0).contains(&record.supported)
            || !(0.0..=1.0).contains(&record.margin)
        {
            return Err(Error::Config(format!(
                "{RECORD}: thresholds must satisfy 0 <= partial <= supported <= 1 and 0 <= margin <= 1"
            )));
        }
        Ok(record)
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(RECORD);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| Error::Config(format!("judge {}: {e}", path.display())))?;
        Self::parse(&text)
    }
}

pub fn is_judge(dir: &Path) -> bool {
    dir.join(RECORD).is_file()
}

fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("the judge runtime starts")
    })
}

fn blocking<T: Send + 'static>(
    work: impl Future<Output = Result<T>> + Send + 'static,
) -> Result<T> {
    let handle = runtime().handle().clone();
    std::thread::spawn(move || handle.block_on(work))
        .join()
        .map_err(|_| Error::Upstream("the LLM judge thread panicked".into()))?
}

pub struct LlmJudge {
    record: JudgeRecord,
    client: Arc<LlmClient>,
    policy: LlmPolicy,
}

impl LlmJudge {
    pub fn new(record: JudgeRecord) -> Result<Self> {
        let client = LlmClient::judge(record.provider.clone())?;
        Ok(Self {
            record,
            client: Arc::new(client),
            policy: LlmPolicy::NoLlm,
        })
    }

    pub fn load(dir: &Path) -> Result<Self> {
        Self::new(JudgeRecord::load(dir)?)
    }

    fn ask(&self, claim: &str, premises: &[String]) -> Result<Vec<f32>> {
        let request = ChatRequest {
            messages: vec![
                Message::system(SYSTEM),
                Message::user(prompt(claim, premises)),
            ],
            model: None,
            max_tokens: MAX_TOKENS,
            temperature: 0.0,
        };
        let client = self.client.clone();
        let provider = self.record.provider.name.clone();
        let policy = self.policy;
        let text = blocking(async move { client.complete(&provider, policy, request).await })?;
        parse_scores(&text, premises.len())
    }
}

impl Verifier for LlmJudge {
    fn id(&self) -> &str {
        &self.record.name
    }

    fn entailment(&self, claim: &str, premises: &[String]) -> Result<Vec<f32>> {
        let mut out = Vec::with_capacity(premises.len());
        for group in premises.chunks(PASSAGES_PER_CALL) {
            out.extend(self.ask(claim, group)?);
        }
        Ok(out)
    }

    fn tuning(&self) -> Option<Tuning> {
        Some(Tuning {
            supported: self.record.supported,
            partial: self.record.partial,
            margin: self.record.margin,
        })
    }

    fn under(&self, policy: LlmPolicy) -> Result<Option<Arc<dyn Verifier>>> {
        if policy != LlmPolicy::RemoteAllowed {
            let client = self.client.clone();
            blocking(async move { client.judge_may_read(policy).await })?;
        }
        Ok(Some(Arc::new(Self {
            record: self.record.clone(),
            client: self.client.clone(),
            policy,
        })))
    }
}

pub fn prompt(claim: &str, premises: &[String]) -> String {
    let mut text = format!("Claim: {claim}\n");
    for (i, premise) in premises.iter().enumerate() {
        text.push_str(&format!("\nPassage {}:\n{}\n", i + 1, premise.trim()));
    }
    text
}

pub fn parse_scores(text: &str, expected: usize) -> Result<Vec<f32>> {
    let bad = || {
        Error::Upstream(format!(
            "the LLM judge did not return {expected} scores in a reply of {} characters",
            text.chars().count()
        ))
    };
    let start = text.find('{').ok_or_else(bad)?;
    let end = text.rfind('}').ok_or_else(bad)?;
    if end < start {
        return Err(bad());
    }
    let value: serde_json::Value = serde_json::from_str(&text[start..=end]).map_err(|_| bad())?;
    let scores: Vec<f32> = value
        .get("scores")
        .and_then(|s| s.as_array())
        .ok_or_else(bad)?
        .iter()
        .map(|s| s.as_f64().map(|v| (v as f32 / 100.0).clamp(0.0, 1.0)))
        .collect::<Option<_>>()
        .ok_or_else(bad)?;
    if scores.len() != expected {
        return Err(bad());
    }
    Ok(scores)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(base_url: &str) -> String {
        serde_json::json!({
            "name": "judge-fixture",
            "provider": {"name": "judge", "base_url": base_url, "model": "fixture", "local": true},
            "supported": 0.6,
        })
        .to_string()
    }

    #[test]
    fn a_record_reads_its_provider_and_defaults() {
        let r = JudgeRecord::parse(&record("http://127.0.0.1:9")).unwrap();
        assert_eq!(r.name, "judge-fixture");
        assert_eq!(r.provider.model, "fixture");
        assert_eq!((r.supported, r.partial, r.margin), (0.6, 0.2, 0.05));
        let crossed = r#"{"name": "x", "provider": {"name": "p", "base_url": "http://h", "model": "m"}, "supported": 0.1, "partial": 0.3}"#;
        assert!(JudgeRecord::parse(crossed).is_err());
    }

    #[test]
    fn scores_are_read_from_the_first_json_object_and_scaled() {
        let got = parse_scores("Here you go: {\"scores\": [100, 35.5, 0]} done", 3).unwrap();
        assert_eq!(got, vec![1.0, 0.355, 0.0]);
        assert_eq!(
            parse_scores("{\"scores\": [250, -4]}", 2).unwrap(),
            vec![1.0, 0.0]
        );
        assert!(parse_scores("{\"scores\": [90]}", 2).is_err());
        let unread = parse_scores("SECRET TEXT", 1).unwrap_err().to_string();
        assert!(!unread.contains("SECRET"), "{unread}");
        assert!(parse_scores("{\"scores\": [\"high\"]}", 1).is_err());
    }

    #[test]
    fn the_prompt_numbers_each_passage() {
        let text = prompt("The cache is flushed.", &["A.".into(), " B. ".into()]);
        assert_eq!(
            text,
            "Claim: The cache is flushed.\n\nPassage 1:\nA.\n\nPassage 2:\nB.\n"
        );
    }

    #[test]
    fn a_judge_on_another_machine_needs_remote_allowed() {
        let judge =
            LlmJudge::new(JudgeRecord::parse(&record("http://192.0.2.7:9/v1")).unwrap()).unwrap();
        assert!(matches!(
            judge.under(LlmPolicy::LocalOnly),
            Err(Error::Policy(_))
        ));
        assert!(judge.under(LlmPolicy::RemoteAllowed).unwrap().is_some());
    }

    #[test]
    fn the_judge_scores_premises_through_an_openai_compatible_endpoint() {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let log = seen.clone();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            for stream in listener.incoming().take(2) {
                let mut stream = stream.unwrap();
                let mut buf = vec![0u8; 1 << 16];
                let mut got = String::new();
                loop {
                    let n = stream.read(&mut buf).unwrap();
                    got.push_str(&String::from_utf8_lossy(&buf[..n]));
                    if let Some(head) = got.find("\r\n\r\n") {
                        let length = got[..head]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if got.len() >= head + 4 + length {
                            break;
                        }
                    }
                }
                let passages = got.matches("Passage ").count();
                log.lock().unwrap().push(got);
                let scores: Vec<String> =
                    (0..passages).map(|i| (90 - 10 * i).to_string()).collect();
                let content = format!("{{\\\"scores\\\": [{}]}}", scores.join(", "));
                let body = format!(
                    "data: {{\"choices\":[{{\"delta\":{{\"content\":\"{content}\"}}}}]}}\n\ndata: [DONE]\n\n"
                );
                let reply = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });
        let unbound =
            LlmJudge::new(JudgeRecord::parse(&record(&format!("http://{addr}/v1"))).unwrap())
                .unwrap();
        assert!(matches!(
            unbound.entailment("The cache is flushed.", &["A.".into()]),
            Err(Error::Policy(_))
        ));
        assert!(matches!(
            unbound.under(LlmPolicy::NoLlm),
            Err(Error::Policy(_))
        ));
        let judge = unbound.under(LlmPolicy::LocalOnly).unwrap().unwrap();
        let premises: Vec<String> = (0..9).map(|i| format!("Evidence {i}.")).collect();
        let scores = judge
            .entailment("The cache is flushed.", &premises)
            .unwrap();
        assert_eq!(scores.len(), 9);
        assert_eq!(&scores[..2], &[0.9, 0.8]);
        assert_eq!(scores[8], 0.9);
        assert_eq!(judge.id(), "judge-fixture");
        assert_eq!(judge.tuning().unwrap().supported, 0.6);
        let requests = seen.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains("The cache is flushed."));
    }
}
