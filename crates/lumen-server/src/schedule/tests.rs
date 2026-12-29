use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use futures::StreamExt;
use futures::future::BoxFuture;
use lumen_core::config::PipelineConfig;
use lumen_llm::{
    ChatRequest, Content, ProviderConfig, ProviderKind, Tools, Turn, TurnEvent, TurnStream, Usage,
};
use lumen_store::{NewProject, ProjectChange, ProjectStatus};

use super::*;
use crate::config::{ConsolidationConfig, ServerConfig};

struct Says<'a> {
    text: &'a str,
    asked: &'a AtomicUsize,
}

impl Model for Says<'_> {
    fn turn<'a>(&'a self, _: ChatRequest, _: &'a Tools) -> BoxFuture<'a, Result<TurnStream>> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let turn = Turn {
            message: Message {
                role: "assistant".into(),
                content: Content::Text(self.text.into()),
            },
            usage: Usage::default(),
        };
        let events = [
            Ok(TurnEvent::Text(self.text.into())),
            Ok(TurnEvent::Done(turn)),
        ];
        Box::pin(async move { Ok(futures::stream::iter(events).boxed()) })
    }
}

fn provider(name: &str, local: bool) -> ProviderConfig {
    ProviderConfig {
        name: name.into(),
        base_url: "http://127.0.0.1:9".into(),
        model: "m".into(),
        api_key_env: None,
        local: Some(local),
        max_concurrency: 1,
        timeout_secs: 1,
        kind: ProviderKind::default(),
        api_version: None,
        named_only: false,
    }
}

fn engine(dir: &Path) -> Arc<Engine> {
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
        providers: vec![provider("local", true), provider("hosted", false)],
        vector_backend: "flat".into(),
        qdrant_url: None,
        require_auth: false,
        rate_per_minute: 6000,
        latency_budget_ms: 20_000,
        no_llm: false,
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

fn daily(zone: &str, starts_at: i64) -> NewSchedule {
    NewSchedule {
        instruction: "Sum up the week\nin five lines".into(),
        provider: "local".into(),
        repeats: Repeats::Daily,
        time_zone: zone.into(),
        starts_at,
        max_minutes: 1,
        max_steps: 5,
    }
}

fn scheduled(engine: &Engine, starts_at: i64) -> (String, Schedule) {
    let new = NewProject {
        name: "p".into(),
        ..NewProject::default()
    };
    let project = engine
        .store
        .create_project(LOCAL_WORKSPACE, &new, "owner")
        .unwrap()
        .id;
    let added = engine
        .store
        .add_schedule(
            LOCAL_WORKSPACE,
            &project,
            &daily("Europe/Belgrade", starts_at),
            "owner",
        )
        .unwrap();
    let enabled = engine
        .store
        .enable_schedule(LOCAL_WORKSPACE, &added.id, starts_at)
        .unwrap();
    (project, enabled)
}

fn at(text: &str) -> i64 {
    text.parse::<Timestamp>().unwrap().as_millisecond()
}

#[test]
fn a_daily_task_keeps_its_wall_time_across_the_clock_change() {
    let task = daily("Europe/Belgrade", at("2026-03-28T07:00:00Z"));
    let next = following(&task, at("2026-03-28T07:00:00Z")).unwrap();
    assert_eq!(next, Some(at("2026-03-29T06:00:00Z")));
}

#[test]
fn runs_missed_while_the_computer_was_off_are_one_run() {
    let task = daily("Europe/Belgrade", at("2026-05-01T07:00:00Z"));
    let next = following(&task, at("2026-05-20T12:00:00Z")).unwrap();
    assert_eq!(next, Some(at("2026-05-21T07:00:00Z")));
}

#[test]
fn a_task_that_runs_once_has_no_next_run_and_a_late_one_runs_now() {
    let task = NewSchedule {
        repeats: Repeats::Once,
        ..daily("UTC", 1_000)
    };
    assert_eq!(following(&task, 2_000).unwrap(), None);
    assert_eq!(first_run(&task, 2_000).unwrap(), 2_000);
}

#[test]
fn a_task_for_a_model_elsewhere_or_without_a_limit_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let refused = |task: NewSchedule| check(&engine, &task).unwrap_err().to_string();
    let hosted = NewSchedule {
        provider: "hosted".into(),
        ..daily("UTC", 0)
    };
    assert!(refused(hosted).contains("on this computer"));
    let unlimited = NewSchedule {
        max_steps: 0,
        ..daily("UTC", 0)
    };
    assert!(refused(unlimited).contains("limit"));
}

#[tokio::test]
async fn a_due_task_saves_one_draft_and_is_not_run_twice() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let now = now_ms();
    let (project, due) = scheduled(&engine, now - 5 * DAY_MS);
    let asked = AtomicUsize::new(0);
    for _ in 0..2 {
        run_due(&engine, now, |_| Says {
            text: "Nothing changed.",
            asked: &asked,
        })
        .await
        .unwrap();
    }
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    let drafts = engine
        .store
        .outputs(LOCAL_WORKSPACE, &project, None)
        .unwrap();
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].title, "Sum up the week");
    let after = engine.store.schedule(LOCAL_WORKSPACE, &due.id).unwrap();
    assert_eq!(after.last_note, "a draft is saved");
    assert!(after.next_run_at.unwrap() > now);
}

#[tokio::test]
async fn a_task_of_an_archived_project_does_not_run() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let now = now_ms();
    let (project, _) = scheduled(&engine, now - DAY_MS);
    let archived = ProjectChange {
        status: Some(ProjectStatus::Archived),
        ..ProjectChange::default()
    };
    engine
        .store
        .update_project(LOCAL_WORKSPACE, &project, &archived)
        .unwrap();
    let asked = AtomicUsize::new(0);
    run_due(&engine, now, |_| Says {
        text: "x",
        asked: &asked,
    })
    .await
    .unwrap();
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_due_task_for_a_model_elsewhere_asks_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let engine = engine(dir.path());
    let now = now_ms();
    let (project, _) = scheduled(&engine, now);
    let task = NewSchedule {
        provider: "hosted".into(),
        ..daily("UTC", now)
    };
    let added = engine
        .store
        .add_schedule(LOCAL_WORKSPACE, &project, &task, "owner")
        .unwrap();
    engine
        .store
        .enable_schedule(LOCAL_WORKSPACE, &added.id, now)
        .unwrap();
    let asked = AtomicUsize::new(0);
    run_due(&engine, now, |_| Says {
        text: "x",
        asked: &asked,
    })
    .await
    .unwrap();
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    let after = engine.store.schedule(LOCAL_WORKSPACE, &added.id).unwrap();
    assert!(after.last_note.contains("on this computer"));
}
