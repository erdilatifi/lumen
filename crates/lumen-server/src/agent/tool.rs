use std::collections::BTreeMap;
use std::sync::Arc;

use futures::future::BoxFuture;
use lumen_actions::{Action, Target, Tool};
use lumen_core::{Error, Result};
use lumen_llm::ToolDef;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub target: Target,
    pub content: Vec<u8>,
    pub preview: Option<Preview>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preview {
    Change {
        before: Option<String>,
        after: Option<String>,
    },
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done(String),
    Failed(String),
    Unknown(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backs {
    Nothing,
    OneItem,
    Several,
}

pub trait AgentTool: Send + Sync {
    fn tool(&self) -> Tool;
    fn description(&self) -> &str;
    fn parameters(&self) -> Value;
    fn propose(&self, input: Value) -> std::result::Result<Proposal, String>;
    fn run(self: Arc<Self>, id: String, action: Action) -> BoxFuture<'static, Outcome>;

    fn brings_outside_text(&self) -> bool {
        true
    }

    fn backs(&self) -> Backs {
        Backs::Nothing
    }

    fn is_described_by_outside_text(&self) -> bool {
        false
    }

    fn repeats(&self, _id: &str, _action: &Action) -> Option<Action> {
        None
    }
}

#[derive(Clone, Default)]
pub struct Kit(BTreeMap<String, Arc<dyn AgentTool>>);

impl Kit {
    pub fn new(tools: impl IntoIterator<Item = Arc<dyn AgentTool>>) -> Result<Self> {
        let mut kit = BTreeMap::new();
        for tool in tools {
            let name = tool.tool().name().to_owned();
            if kit.insert(name.clone(), tool).is_some() {
                return Err(Error::Config(format!("two tools are named '{name}'")));
            }
        }
        Ok(Self(kit))
    }

    pub fn get(&self, name: &str) -> Option<&Arc<dyn AgentTool>> {
        self.0.get(name)
    }

    pub fn names(&self) -> String {
        self.0.keys().cloned().collect::<Vec<_>>().join(", ")
    }

    pub fn holds_outside_text(&self) -> bool {
        self.0.values().any(|t| t.is_described_by_outside_text())
    }

    pub fn defs(&self) -> Vec<ToolDef> {
        self.0
            .iter()
            .map(|(name, tool)| ToolDef {
                name: name.clone(),
                description: tool.description().to_owned(),
                parameters: tool.parameters(),
            })
            .collect()
    }
}
