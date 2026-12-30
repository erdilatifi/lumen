use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures::future::BoxFuture;
use lumen_core::{Error, Result};
use lumen_store::{BackgroundJob, Job};
use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;

use crate::engine::Engine;
use crate::ingest::TrackedJob;

const PAUSED: &str = "background.paused";
const LOOK_EVERY: Duration = Duration::from_secs(2);
const ASK_EVERY: Duration = Duration::from_millis(100);
const GRACE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Stopped,
}

pub trait Work: Send + Sync {
    fn kind(&self) -> &'static str;

    fn needs_mb(&self) -> u64 {
        0
    }

    fn runs_on_battery(&self) -> bool {
        false
    }

    fn run<'a>(&'a self, subject: &'a str, turn: &'a Turn) -> BoxFuture<'a, Result<Outcome>>;
}

pub trait Machine: Send + Sync {
    fn on_battery(&self) -> bool;
    fn free_mb(&self) -> Option<u64>;

    fn input_idle_ms(&self) -> Option<u64> {
        None
    }

    fn awake_ms(&self) -> Option<u64> {
        None
    }
}

pub struct ThisMachine;

impl Machine for ThisMachine {
    fn on_battery(&self) -> bool {
        lumen_models::on_battery()
    }

    fn free_mb(&self) -> Option<u64> {
        lumen_models::free_ram_mb()
    }

    fn input_idle_ms(&self) -> Option<u64> {
        lumen_models::input_idle_ms()
    }

    fn awake_ms(&self) -> Option<u64> {
        lumen_models::awake_ms()
    }
}

pub struct Signals {
    wake: Notify,
    stopping: watch::Sender<bool>,
    asked_again: Mutex<HashSet<String>>,
}

impl Default for Signals {
    fn default() -> Self {
        Self {
            wake: Notify::new(),
            stopping: watch::Sender::new(false),
            asked_again: Mutex::default(),
        }
    }
}

impl Signals {
    pub fn stop(&self) {
        self.stopping.send_replace(true);
    }

    fn asked_again(&self) -> MutexGuard<'_, HashSet<String>> {
        self.asked_again.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn stopped(&self) -> bool {
        *self.stopping.borrow()
    }

    async fn until_stopped(&self) {
        let _ = self.stopping.subscribe().wait_for(|stop| *stop).await;
    }
}

impl Engine {
    pub fn queue_background(
        &self,
        kind: &str,
        subject: &str,
        collection: Option<&str>,
    ) -> Result<Job> {
        let mut asked_again = self.background.asked_again();
        let job = self.store.queue_background(kind, subject, collection)?;
        if job.status == "running" {
            asked_again.insert(job.id.clone());
        }
        self.background.wake.notify_one();
        Ok(job)
    }

    pub fn pause_background(&self) -> Result<()> {
        std::fs::write(self.config.data_dir.join(PAUSED), "")?;
        Ok(())
    }

    pub fn resume_background(&self) -> Result<()> {
        match std::fs::remove_file(self.config.data_dir.join(PAUSED)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => self.background.wake.notify_one(),
        }
        Ok(())
    }

    pub fn background_paused(&self) -> bool {
        self.config.data_dir.join(PAUSED).exists()
    }

    pub(crate) fn user_waits(&self) -> bool {
        self.metrics.in_flight.load(Ordering::Relaxed) > 0
    }
}

struct Limits {
    engine: Arc<Engine>,
    machine: Arc<dyn Machine>,
    needs_mb: u64,
    runs_on_battery: bool,
}

impl Limits {
    fn reason_to_stop(&self, needs_mb: u64) -> Option<&'static str> {
        let least = self.engine.config.consolidation.min_free_mb + needs_mb;
        if self.engine.background.stopped() {
            Some("the server stops")
        } else if self.engine.background_paused() {
            Some("paused")
        } else if !self.runs_on_battery && self.machine.on_battery() {
            Some("the computer runs on battery")
        } else if self.machine.free_mb().is_some_and(|free| free < least) {
            Some("too little free memory")
        } else {
            None
        }
    }
}

pub struct Turn {
    limits: Limits,
    job: TrackedJob,
}

impl Turn {
    pub fn engine(&self) -> &Arc<Engine> {
        &self.limits.engine
    }

    pub fn report(&self, progress: f64, message: &str) {
        self.job.set("running", progress, message);
    }

    pub async fn may_go_on(&self) -> bool {
        loop {
            if self.limits.reason_to_stop(0).is_some() {
                return false;
            }
            if !self.must_wait() {
                return true;
            }
            tokio::time::sleep(ASK_EVERY).await;
        }
    }

    fn must_wait(&self) -> bool {
        let engine = &self.limits.engine;
        engine.user_waits()
            || engine.consolidating.load(Ordering::Acquire)
            || engine
                .store
                .other_job_running(&self.job.job.id)
                .unwrap_or(true)
    }
}

pub struct Queue {
    engine: Arc<Engine>,
    machine: Arc<dyn Machine>,
    works: Vec<Arc<dyn Work>>,
}

pub struct Running {
    engine: Arc<Engine>,
    task: JoinHandle<()>,
}

impl Running {
    pub async fn stop(self) {
        self.engine.background.stop();
        if let Err(error) = self.task.await {
            tracing::warn!(%error, "the background queue ended early");
        }
    }
}

pub fn spawn(engine: Arc<Engine>, works: Vec<Arc<dyn Work>>, machine: Arc<dyn Machine>) -> Running {
    let queue = Queue {
        engine: engine.clone(),
        machine,
        works,
    };
    Running {
        engine,
        task: tokio::spawn(async move { queue.run().await }),
    }
}

impl Queue {
    async fn run(&self) {
        while !self.engine.background.stopped() {
            match self.take() {
                Ok(Some((work, taken))) => self.work_on(work, taken).await,
                Ok(None) => self.rest().await,
                Err(error) => {
                    tracing::warn!(%error, "background work could not be read");
                    self.rest().await;
                }
            }
        }
    }

    async fn rest(&self) {
        tokio::select! {
            () = self.engine.background.wake.notified() => {}
            () = self.engine.background.until_stopped() => {}
            () = tokio::time::sleep(LOOK_EVERY) => {}
        }
    }

    fn limits(&self, work: &dyn Work) -> Limits {
        Limits {
            engine: self.engine.clone(),
            machine: self.machine.clone(),
            needs_mb: work.needs_mb(),
            runs_on_battery: work.runs_on_battery(),
        }
    }

    fn take(&self) -> Result<Option<(Arc<dyn Work>, BackgroundJob)>> {
        if self.engine.user_waits() || self.engine.consolidating.load(Ordering::Acquire) {
            return Ok(None);
        }
        let ready: Vec<&Arc<dyn Work>> = self
            .works
            .iter()
            .filter(|work| {
                let limits = self.limits(work.as_ref());
                limits.reason_to_stop(limits.needs_mb).is_none()
            })
            .collect();
        let kinds: Vec<&str> = ready.iter().map(|work| work.kind()).collect();
        if kinds.is_empty() {
            return Ok(None);
        }
        let Some(taken) = self.engine.store.take_background(&kinds)? else {
            return Ok(None);
        };
        Ok(ready
            .into_iter()
            .find(|work| work.kind() == taken.job.kind)
            .map(|work| (work.clone(), taken)))
    }

    async fn work_on(&self, work: Arc<dyn Work>, taken: BackgroundJob) {
        let (id, collection) = (taken.job.id.clone(), taken.job.collection_id.clone());
        let subject = taken.subject.clone();
        self.engine.background.asked_again().remove(&id);
        let kind = work.kind();
        self.finish(work, taken).await;
        let asked_again = self.engine.background.asked_again().remove(&id);
        if asked_again
            && let Err(error) = self
                .engine
                .queue_background(kind, &subject, collection.as_deref())
        {
            tracing::warn!(%error, "background work that was asked for again could not be queued");
        }
    }

    async fn finish(&self, work: Arc<dyn Work>, taken: BackgroundJob) {
        let job = TrackedJob {
            engine: self.engine.clone(),
            job: taken.job,
        };
        let turn = Arc::new(Turn {
            limits: self.limits(work.as_ref()),
            job: job.clone(),
        });
        let mut task = {
            let turn = turn.clone();
            tokio::spawn(async move {
                if !turn.may_go_on().await {
                    return Ok(Outcome::Stopped);
                }
                work.run(&taken.subject, &turn).await
            })
        };
        let ended = tokio::select! {
            ended = &mut task => ended,
            () = self.stop_overdue() => {
                task.abort();
                task.await
            }
        };
        match ended {
            Ok(Ok(Outcome::Done)) => job.set("succeeded", 1.0, "done"),
            Ok(Ok(Outcome::Stopped)) => {
                let reason = turn.limits.reason_to_stop(0).unwrap_or("stopped");
                job.put_back(reason);
            }
            Ok(Err(error)) => job.set("failed", 0.0, &error.to_string()),
            Err(error) if error.is_cancelled() => job.put_back("the server stops"),
            Err(_) => job.set(
                "failed",
                0.0,
                &Error::Model("the work crashed".into()).to_string(),
            ),
        }
    }

    async fn stop_overdue(&self) {
        self.engine.background.until_stopped().await;
        tokio::time::sleep(GRACE).await;
    }
}
