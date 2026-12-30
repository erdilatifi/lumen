use std::path::Path;
use std::sync::Arc;

use futures::FutureExt;
use futures::future::BoxFuture;
use lumen_actions::{Action, Class, Tool};
use lumen_core::Result;
use lumen_core::config::PipelineConfig;
use lumen_store::{
    AgentTaskStart, AgentTaskState, LOCAL_WORKSPACE, NewAgentTask, NewProject, Project,
};
use serde_json::Value;
use tokio::sync::mpsc;

use super::{Basis, DEFAULT_LIMITS, ENABLED, Guard, Guarded, see_through};
use crate::access::Caller;
use crate::agent::{AgentTool, Kit, Outcome, Proposal, Report, Stop};
use crate::config::{ConsolidationConfig, ServerConfig};
use crate::engine::Engine;

fn open(dir: &Path) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
        models_dir: dir.join("models"),
        web_dir: None,
        pipeline,
        providers: Vec::new(),
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 6000,
        latency_budget_ms: 20_000,
        no_llm: true,
        verify_open: false,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling: Default::default(),
        capture_verify: false,
        retention_days: 90,
        review: Default::default(),
        consolidation: ConsolidationConfig {
            nightly: false,
            min_free_mb: 0,
            ..Default::default()
        },
    })
    .unwrap()
}

fn guard_for(engine: &Arc<Engine>, conversation: String, project: Project) -> Guard {
    Guard {
        engine: Arc::clone(engine),
        basis: Arc::new(Basis {
            caller: Caller::Owner,
            conversation,
            project,
            folder: None,
            connection: "c".into(),
            model: "m".into(),
            provider: "mine".into(),
            host: None,
            local: true,
        }),
        broken: Arc::default(),
        stop: Stop::default(),
    }
}

struct DescribedOutside;

impl AgentTool for DescribedOutside {
    fn tool(&self) -> Tool {
        Tool::classified("described", Class::ReadInside)
    }

    fn description(&self) -> &str {
        "a tool whose description came from a file"
    }

    fn parameters(&self) -> Value {
        Value::Null
    }

    fn propose(&self, _input: Value) -> std::result::Result<Proposal, String> {
        Err("never proposed".into())
    }

    fn run(self: Arc<Self>, _id: String, _action: Action) -> BoxFuture<'static, Outcome> {
        async { Outcome::Failed("never run".into()) }.boxed()
    }

    fn is_described_by_outside_text(&self) -> bool {
        true
    }
}

#[tokio::test]
async fn a_guarded_tool_still_says_its_description_is_outside_text() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path());
    let new = NewProject {
        name: "work".into(),
        ..Default::default()
    };
    let project = engine
        .store
        .create_project(LOCAL_WORKSPACE, &new, "owner")
        .unwrap();
    let guarded: Arc<dyn AgentTool> = Arc::new(Guarded {
        tool: Arc::new(DescribedOutside),
        guard: guard_for(&engine, "chat".into(), project),
    });

    assert!(Kit::new([guarded]).unwrap().holds_outside_text());
}

fn breaks() -> Result<Report> {
    panic!("the model broke")
}

#[tokio::test]
async fn a_task_that_panics_is_closed_as_failed_and_frees_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path());
    engine.store.set_setting(ENABLED, "true").unwrap();
    let new = NewProject {
        name: "work".into(),
        ..Default::default()
    };
    let project = engine
        .store
        .create_project(LOCAL_WORKSPACE, &new, "owner")
        .unwrap();
    let chat = engine
        .store
        .create_conversation(LOCAL_WORKSPACE, &project.id, "Task", "owner")
        .unwrap();
    let new = NewAgentTask {
        conversation_id: chat.id.clone(),
        request_id: "a".into(),
        connection_id: "c".into(),
        model: "m".into(),
        folder: None,
        text: "Sort the files".into(),
        limits: DEFAULT_LIMITS,
    };
    let started = engine
        .store
        .start_agent_task(LOCAL_WORKSPACE, &new, "owner", 1)
        .unwrap();
    let AgentTaskStart::Started(task) = started else {
        panic!("the task was already there");
    };
    let guard = guard_for(&engine, chat.id, project);
    engine
        .agent_stops()
        .insert(task.id.clone(), guard.stop.clone());
    let (_events, received) = mpsc::unbounded_channel();

    see_through(guard, (*task).clone(), String::new(), received, async {
        breaks()
    })
    .await;

    let after = engine
        .store
        .agent_task(LOCAL_WORKSPACE, &task.id)
        .unwrap()
        .unwrap();
    assert_eq!(after.state, AgentTaskState::Ended, "{after:?}");
    assert_eq!(after.ending.as_deref(), Some("failed"), "{after:?}");
    assert!(engine.agent_stops().is_empty());
}
