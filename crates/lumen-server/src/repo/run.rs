use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use lumen_core::{Error, Result, now_ms};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt};
use uuid::Uuid;

use super::environment;
use super::tree::Tree;

const DRAIN: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct Command {
    pub argv: Vec<String>,
    pub dir: PathBuf,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub time: Duration,
    pub output_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(600),
            output_bytes: 256 * 1024,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Ending {
    Exited { code: Option<i32> },
    TimedOut,
    Stopped,
    NotStarted { reason: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
    pub first: String,
    pub last: String,
    pub dropped_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRecord {
    pub id: String,
    pub argv: Vec<String>,
    pub dir: PathBuf,
    pub started_at: i64,
    pub duration_ms: u64,
    pub ending: Ending,
    pub stdout: Output,
    pub stderr: Output,
}

pub struct Runs {
    dir: PathBuf,
}

impl Runs {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub async fn run(
        &self,
        command: &Command,
        limits: Limits,
        stop: impl Future<Output = ()>,
    ) -> Result<RunRecord> {
        let Some((program, args)) = command.argv.split_first().filter(|(p, _)| !p.is_empty())
        else {
            return Err(Error::Invalid("a command needs a program".into()));
        };
        if !command.dir.is_dir() {
            return Err(Error::Invalid(format!(
                "{} is not a folder",
                command.dir.display()
            )));
        }
        let id = Uuid::new_v4().to_string();
        let home = Home::create(&self.dir, &id)?;
        let mut process = tokio::process::Command::new(program);
        process
            .args(args)
            .current_dir(&command.dir)
            .env_clear()
            .envs(environment::for_program(&home.0))
            .envs(command.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let started_at = now_ms();
        let clock = Instant::now();
        let (ending, stdout, stderr) = match Tree::spawn(&mut process, &id) {
            Ok(tree) => watched(tree, limits, stop).await?,
            Err(e) => {
                let reason = e.to_string();
                (
                    Ending::NotStarted { reason },
                    Output::default(),
                    Output::default(),
                )
            }
        };
        let record = RunRecord {
            id,
            argv: command.argv.clone(),
            dir: command.dir.clone(),
            started_at,
            duration_ms: clock.elapsed().as_millis() as u64,
            ending,
            stdout,
            stderr,
        };
        self.save(&record)?;
        Ok(record)
    }

    pub fn load(&self, id: &str) -> Result<RunRecord> {
        let id = Uuid::parse_str(id).map_err(|_| Error::Invalid(format!("run id '{id}'")))?;
        let text = std::fs::read(self.path(&id.to_string())).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Error::NotFound(format!("run {id}")),
            _ => Error::Io(e),
        })?;
        serde_json::from_slice(&text).map_err(|e| Error::Storage(format!("run {id}: {e}")))
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    fn save(&self, record: &RunRecord) -> Result<()> {
        let text = serde_json::to_vec_pretty(record)
            .map_err(|e| Error::Storage(format!("run {}: {e}", record.id)))?;
        let path = self.path(&record.id);
        let partial = path.with_extension("partial");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&partial)?;
        file.write_all(&text)?;
        file.sync_all()?;
        Ok(std::fs::rename(&partial, &path)?)
    }
}

struct Home(PathBuf);

impl Home {
    fn create(dir: &Path, id: &str) -> Result<Self> {
        let home = std::path::absolute(dir)?.join(format!("{id}.home"));
        std::fs::create_dir_all(&home)?;
        Ok(Self(home))
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            tracing::warn!("{} was not removed: {e}", self.0.display());
        }
    }
}

async fn watched(
    mut tree: Tree,
    limits: Limits,
    stop: impl Future<Output = ()>,
) -> Result<(Ending, Output, Output)> {
    let stdout = Reader::start(tree.child.stdout.take(), limits.output_bytes);
    let stderr = Reader::start(tree.child.stderr.take(), limits.output_bytes);
    let ending = tokio::select! {
        biased;
        status = tree.child.wait() => Ending::Exited { code: status?.code() },
        () = stop => Ending::Stopped,
        () = tokio::time::sleep(limits.time) => Ending::TimedOut,
    };
    tree.kill();
    tree.child.wait().await?;
    let drained = Instant::now() + DRAIN;
    Ok((
        ending,
        stdout.finish(drained).await,
        stderr.finish(drained).await,
    ))
}

struct Reader {
    kept: Arc<Mutex<Kept>>,
    task: tokio::task::JoinHandle<()>,
}

impl Reader {
    fn start(pipe: Option<impl AsyncRead + Unpin + Send + 'static>, limit: usize) -> Self {
        let kept = Arc::new(Mutex::new(Kept::new(limit)));
        let writer = kept.clone();
        let task = tokio::spawn(async move {
            let Some(mut pipe) = pipe else { return };
            let mut buffer = vec![0; 64 * 1024];
            while let Ok(read @ 1..) = pipe.read(&mut buffer).await {
                writer
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(&buffer[..read]);
            }
        });
        Self { kept, task }
    }

    async fn finish(mut self, deadline: Instant) -> Output {
        if tokio::time::timeout_at(deadline.into(), &mut self.task)
            .await
            .is_err()
        {
            self.task.abort();
        }
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .output()
    }
}

struct Kept {
    first: Vec<u8>,
    first_limit: usize,
    last: VecDeque<u8>,
    last_limit: usize,
    dropped: u64,
}

impl Kept {
    fn new(limit: usize) -> Self {
        Self {
            first: Vec::new(),
            first_limit: limit / 2,
            last: VecDeque::new(),
            last_limit: limit - limit / 2,
            dropped: 0,
        }
    }

    fn push(&mut self, bytes: &[u8]) {
        let room = self.first_limit - self.first.len();
        let (first, last) = bytes.split_at(room.min(bytes.len()));
        self.first.extend_from_slice(first);
        self.last.extend(last);
        let excess = self.last.len().saturating_sub(self.last_limit);
        self.last.drain(..excess);
        self.dropped += excess as u64;
    }

    fn output(&mut self) -> Output {
        if self.dropped == 0 {
            self.first.extend(self.last.drain(..));
        }
        Output {
            first: String::from_utf8_lossy(&self.first).into_owned(),
            last: String::from_utf8_lossy(self.last.make_contiguous()).into_owned(),
            dropped_bytes: self.dropped,
        }
    }
}
