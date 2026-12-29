use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use lumen_core::config::PipelineConfig;
use lumen_core::{Error, Result};
use lumen_server::background::{self, Machine, Outcome, Running, Turn, Work};
use lumen_server::{Engine, ServerConfig};

const KIND: &str = "count";
const STEPS: usize = 5;
const ROOM_MB: u64 = 100;
const HOUR_MS: i64 = 3_600_000;

fn open(dir: &Path) -> Arc<Engine> {
    let mut pipeline = PipelineConfig {
        embedder: "hash-256".into(),
        ..PipelineConfig::default()
    };
    pipeline.verify.model = "lexical".into();
    pipeline.rerank.model = "lexical".into();
    Engine::new(ServerConfig {
        data_dir: dir.to_path_buf(),
        configs_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configs"),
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
        verify_open: true,
        verify_limits: lumen_verify::Limits::default(),
        glossary: Default::default(),
        sampling: Default::default(),
        capture_verify: false,
        retention_days: 90,
        review: Default::default(),
        consolidation: Default::default(),
    })
    .unwrap()
}

struct Laptop {
    on_battery: AtomicBool,
    free_mb: AtomicU64,
}

impl Machine for Laptop {
    fn on_battery(&self) -> bool {
        self.on_battery.load(Ordering::Relaxed)
    }

    fn free_mb(&self) -> Option<u64> {
        Some(self.free_mb.load(Ordering::Relaxed))
    }
}

fn laptop() -> Arc<Laptop> {
    Arc::new(Laptop {
        on_battery: AtomicBool::new(false),
        free_mb: AtomicU64::new(1 << 20),
    })
}

#[derive(Default)]
struct Counting {
    held: AtomicBool,
    deaf: AtomicBool,
    broken: AtomicBool,
    inside: AtomicUsize,
    most_inside: AtomicUsize,
    starts: Mutex<Vec<String>>,
    done: Mutex<Vec<(String, usize)>>,
}

struct Inside<'a>(&'a AtomicUsize);

impl Drop for Inside<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Counting {
    fn steps(&self) -> usize {
        self.done.lock().unwrap().len()
    }

    fn starts(&self) -> Vec<String> {
        self.starts.lock().unwrap().clone()
    }

    async fn count(&self, subject: &str, turn: &Turn) -> Result<Outcome> {
        let inside = self.inside.fetch_add(1, Ordering::SeqCst) + 1;
        let _inside = Inside(&self.inside);
        self.most_inside.fetch_max(inside, Ordering::SeqCst);
        self.starts.lock().unwrap().push(subject.into());
        if self.broken.load(Ordering::SeqCst) {
            return Err(Error::Invalid("broken on purpose".into()));
        }
        for step in 0..STEPS {
            if self.done.lock().unwrap().contains(&(subject.into(), step)) {
                continue;
            }
            while self.held.load(Ordering::SeqCst) || self.deaf.load(Ordering::SeqCst) {
                if !self.deaf.load(Ordering::SeqCst) && !turn.may_go_on().await {
                    return Ok(Outcome::Stopped);
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            if !turn.may_go_on().await {
                return Ok(Outcome::Stopped);
            }
            self.done.lock().unwrap().push((subject.into(), step));
        }
        Ok(Outcome::Done)
    }
}

struct Counter(Arc<Counting>);

impl Work for Counter {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn needs_mb(&self) -> u64 {
        ROOM_MB
    }

    fn run<'a>(&'a self, subject: &'a str, turn: &'a Turn) -> BoxFuture<'a, Result<Outcome>> {
        Box::pin(self.0.count(subject, turn))
    }
}

fn start(engine: &Arc<Engine>, counting: &Arc<Counting>, machine: &Arc<Laptop>) -> Running {
    background::spawn(
        engine.clone(),
        vec![Arc::new(Counter(counting.clone()))],
        machine.clone(),
    )
}

async fn until(what: &str, met: impl Fn() -> bool) {
    let started = Instant::now();
    while !met() {
        assert!(started.elapsed() < Duration::from_secs(20), "never: {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn a_while() {
    tokio::time::sleep(Duration::from_millis(400)).await;
}

fn status(engine: &Engine, id: &str) -> String {
    engine.store.job(id).unwrap().unwrap().status
}

fn message(engine: &Engine, id: &str) -> String {
    let job = engine.store.job(id).unwrap().unwrap();
    job.message.unwrap_or_default()
}

#[tokio::test]
async fn work_runs_one_at_a_time_and_each_piece_once() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, counting, machine) = (open(dir.path()), Arc::default(), laptop());
    let _running = start(&engine, &counting, &machine);
    let ids: Vec<String> = ["a", "b", "c", "a", "b"]
        .iter()
        .map(|s| engine.queue_background(KIND, s, None).unwrap().id)
        .collect();
    until("all done", || {
        ids.iter().all(|id| status(&engine, id) == "succeeded")
    })
    .await;
    assert_eq!(counting.most_inside.load(Ordering::SeqCst), 1);
    assert_eq!(counting.steps(), 3 * STEPS);
}

#[tokio::test]
async fn a_pause_stops_running_work_outlives_a_restart_and_ends_with_resume() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, counting, machine) = (open(dir.path()), Arc::<Counting>::default(), laptop());
    counting.held.store(true, Ordering::SeqCst);
    let running = start(&engine, &counting, &machine);
    let id = engine.queue_background(KIND, "a", None).unwrap().id;
    until("started", || counting.starts().len() == 1).await;
    engine.pause_background().unwrap();
    until("put back", || status(&engine, &id) == "waiting").await;
    assert_eq!(message(&engine, &id), "paused");
    counting.held.store(false, Ordering::SeqCst);
    running.stop().await;
    drop(engine);

    let engine = open(dir.path());
    assert!(engine.background_paused());
    let _running = start(&engine, &counting, &machine);
    a_while().await;
    assert_eq!((counting.starts().len(), counting.steps()), (1, 0));
    engine.resume_background().unwrap();
    engine.resume_background().unwrap();
    until("done", || status(&engine, &id) == "succeeded").await;
    assert_eq!(counting.steps(), STEPS);
}

#[tokio::test]
async fn work_steps_back_while_a_user_waits_and_then_goes_on_from_there() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, counting, machine) = (open(dir.path()), Arc::<Counting>::default(), laptop());
    let waiting = &engine.metrics.in_flight;
    waiting.store(1, Ordering::Relaxed);
    let _running = start(&engine, &counting, &machine);
    let id = engine.queue_background(KIND, "a", None).unwrap().id;
    a_while().await;
    assert_eq!(status(&engine, &id), "waiting");
    counting.held.store(true, Ordering::SeqCst);
    waiting.store(0, Ordering::Relaxed);
    until("started", || counting.starts().len() == 1).await;
    waiting.store(1, Ordering::Relaxed);
    a_while().await;
    counting.held.store(false, Ordering::SeqCst);
    a_while().await;
    assert_eq!(counting.steps(), 0);
    assert_eq!(status(&engine, &id), "running");
    waiting.store(0, Ordering::Relaxed);
    until("done", || status(&engine, &id) == "succeeded").await;
    assert_eq!((counting.starts().len(), counting.steps()), (1, STEPS));
}

#[tokio::test]
async fn work_steps_back_for_an_import_the_user_started() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, counting, machine) = (open(dir.path()), Arc::<Counting>::default(), laptop());
    counting.held.store(true, Ordering::SeqCst);
    let _running = start(&engine, &counting, &machine);
    let id = engine.queue_background(KIND, "a", None).unwrap().id;
    until("started", || counting.starts().len() == 1).await;
    let (import, _) = engine.store.create_job("ingest", None, None).unwrap();
    a_while().await;
    counting.held.store(false, Ordering::SeqCst);
    a_while().await;
    assert_eq!(counting.steps(), 0);
    let end = |status| engine.store.update_job(&import.id, status, 1.0, None);
    end("succeeded").unwrap();
    until("done", || status(&engine, &id) == "succeeded").await;
}

#[tokio::test]
async fn work_that_is_stopped_in_the_middle_goes_on_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, counting, machine) = (open(dir.path()), Arc::<Counting>::default(), laptop());
    counting.held.store(true, Ordering::SeqCst);
    counting.done.lock().unwrap().push(("a".into(), 0));
    let running = start(&engine, &counting, &machine);
    let id = engine.queue_background(KIND, "a", None).unwrap().id;
    until("started", || counting.starts().len() == 1).await;
    running.stop().await;
    assert_eq!(status(&engine, &id), "waiting");
    assert_eq!(message(&engine, &id), "the server stops");
    assert_eq!(counting.inside.load(Ordering::SeqCst), 0);
    drop(engine);

    counting.held.store(false, Ordering::SeqCst);
    let engine = open(dir.path());
    let _running = start(&engine, &counting, &machine);
    until("done", || status(&engine, &id) == "succeeded").await;
    assert_eq!(counting.steps(), STEPS);
}

#[tokio::test]
async fn work_that_does_not_listen_is_ended_when_the_server_stops() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, counting, machine) = (open(dir.path()), Arc::<Counting>::default(), laptop());
    counting.deaf.store(true, Ordering::SeqCst);
    let running = start(&engine, &counting, &machine);
    let id = engine.queue_background(KIND, "a", None).unwrap().id;
    until("started", || counting.starts().len() == 1).await;
    let ended = tokio::time::timeout(Duration::from_secs(15), running.stop()).await;
    assert!(ended.is_ok());
    assert_eq!(counting.inside.load(Ordering::SeqCst), 0);
    assert_eq!(status(&engine, &id), "waiting");
}

#[tokio::test]
async fn work_of_a_server_that_was_killed_is_taken_up_again() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path());
    let id = engine.queue_background(KIND, "a", None).unwrap().id;
    assert!(engine.store.take_background(&[KIND]).unwrap().is_some());
    drop(engine);
    rusqlite::Connection::open(dir.path().join("lumen.db"))
        .unwrap()
        .execute(
            "UPDATE jobs SET heartbeat_at = heartbeat_at - ?1",
            [HOUR_MS],
        )
        .unwrap();
    let (engine, counting, machine) = (open(dir.path()), Arc::default(), laptop());
    assert_eq!(status(&engine, &id), "interrupted");
    let _running = start(&engine, &counting, &machine);
    until("done", || status(&engine, &id) == "succeeded").await;
    assert_eq!(counting.steps(), STEPS);
}

#[tokio::test]
async fn little_memory_or_a_battery_holds_work_back() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, counting, machine) = (open(dir.path()), Arc::<Counting>::default(), laptop());
    let least = engine.config.consolidation.min_free_mb;
    machine
        .free_mb
        .store(least + ROOM_MB - 1, Ordering::Relaxed);
    counting.held.store(true, Ordering::SeqCst);
    let _running = start(&engine, &counting, &machine);
    let id = engine.queue_background(KIND, "a", None).unwrap().id;
    a_while().await;
    assert_eq!(status(&engine, &id), "waiting");

    machine.free_mb.store(least + ROOM_MB, Ordering::Relaxed);
    until("started", || counting.starts().len() == 1).await;
    machine.free_mb.store(least, Ordering::Relaxed);
    a_while().await;
    assert_eq!(status(&engine, &id), "running");
    machine.free_mb.store(least - 1, Ordering::Relaxed);
    until("put back", || status(&engine, &id) == "waiting").await;
    assert_eq!(message(&engine, &id), "too little free memory");

    machine.on_battery.store(true, Ordering::Relaxed);
    machine.free_mb.store(1 << 20, Ordering::Relaxed);
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(counting.starts().len(), 1);
    machine.on_battery.store(false, Ordering::Relaxed);
    until("started again", || counting.starts().len() == 2).await;
    machine.on_battery.store(true, Ordering::Relaxed);
    until("put back", || status(&engine, &id) == "waiting").await;
    assert_eq!(message(&engine, &id), "the computer runs on battery");
}

#[tokio::test]
async fn work_asked_for_while_it_runs_runs_once_more() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, counting, machine) = (open(dir.path()), Arc::<Counting>::default(), laptop());
    counting.held.store(true, Ordering::SeqCst);
    let _running = start(&engine, &counting, &machine);
    let ask = || engine.queue_background(KIND, "a", None).unwrap().id;
    let id = ask();
    until("started", || counting.starts().len() == 1).await;
    assert_eq!((ask(), ask()), (id.clone(), id.clone()));
    counting.held.store(false, Ordering::SeqCst);
    until("a second run", || counting.starts().len() == 2).await;
    until("done", || status(&engine, &id) == "succeeded").await;
    a_while().await;
    assert_eq!(counting.starts(), ["a", "a"]);
}

#[tokio::test]
async fn failed_work_says_why_and_does_not_hold_up_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, counting, machine) = (open(dir.path()), Arc::<Counting>::default(), laptop());
    counting.broken.store(true, Ordering::SeqCst);
    let _running = start(&engine, &counting, &machine);
    let id = engine.queue_background(KIND, "a", None).unwrap().id;
    until("failed", || status(&engine, &id) == "failed").await;
    assert!(message(&engine, &id).contains("broken on purpose"));
    counting.broken.store(false, Ordering::SeqCst);
    let next = engine.queue_background(KIND, "b", None).unwrap().id;
    until("done", || status(&engine, &next) == "succeeded").await;
    assert_eq!(status(&engine, &id), "failed");
    assert_eq!(counting.starts(), ["a", "b"]);
}

#[tokio::test]
async fn a_server_with_a_queue_still_ends_when_it_is_asked_to() {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let serving = lumen_server::api::serve(open(dir.path()), listener, async {});
    let ended = tokio::time::timeout(Duration::from_secs(5), serving).await;
    ended.unwrap().unwrap();
}
