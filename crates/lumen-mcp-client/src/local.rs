use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use lumen_process::{Tree, environment};
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::ChildStdin;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout, timeout_at};
use uuid::Uuid;

use crate::fault::Fault;
use crate::protocol::{self, METHOD_NOT_FOUND, Reply, Request};

const QUEUE: usize = 16;
const GRACE: Duration = Duration::from_secs(2);
const ENDED: &str = "the program ended";

pub struct Program {
    pub argv: Vec<String>,
    pub secrets: Vec<(String, String)>,
    pub home: PathBuf,
}

pub struct Local {
    outgoing: mpsc::Sender<String>,
    calls: Arc<Calls>,
    next: AtomicU64,
    answers_requests: Arc<AtomicBool>,
    max: usize,
    tasks: JoinSet<()>,
}

impl Local {
    pub fn start(program: &Program, max: usize) -> Result<Self, Fault> {
        let not_started = |e: std::io::Error| Fault::NotSent(format!("the program: {e}"));
        let (name, args) = program
            .argv
            .split_first()
            .ok_or_else(|| Fault::NotSent("no program is given".into()))?;
        std::fs::create_dir_all(&program.home).map_err(not_started)?;
        let home = std::path::absolute(&program.home).map_err(not_started)?;
        let mut command = tokio::process::Command::new(name);
        command
            .args(args)
            .current_dir(&home)
            .env_clear()
            .envs(environment::for_program(&home))
            .envs(program.secrets.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut tree =
            Tree::spawn(&mut command, &Uuid::now_v7().to_string()).map_err(not_started)?;
        let (Some(stdin), Some(stdout)) = (tree.child.stdin.take(), tree.child.stdout.take())
        else {
            return Err(Fault::NotSent("the program has no input or output".into()));
        };
        let (outgoing, queue) = mpsc::channel(QUEUE);
        let calls = Arc::new(Calls::default());
        let answers_requests = Arc::new(AtomicBool::new(false));
        let mut tasks = JoinSet::new();
        tasks.spawn(write(stdin, queue));
        tasks.spawn(
            Reader {
                tree,
                lines: Lines::new(BufReader::new(stdout), max),
                calls: calls.clone(),
                outgoing: outgoing.downgrade(),
                answers_requests: answers_requests.clone(),
            }
            .run(),
        );
        Ok(Self {
            outgoing,
            calls,
            next: AtomicU64::new(1),
            answers_requests,
            max,
            tasks,
        })
    }

    pub fn answer_requests(&self) {
        self.answers_requests.store(true, Ordering::Relaxed);
    }

    pub async fn request(&self, request: &Request, limit: Duration) -> Result<Reply, Fault> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let line = protocol::request(id, request.method, &request.params);
        if line.len() > self.max {
            return Err(Fault::NotSent("the request is too large".into()));
        }
        let mut call = self.call(id, request.method.starts_with("tools/"))?;
        let answer = async {
            self.outgoing
                .send(line)
                .await
                .map_err(|_| Fault::NotSent(ENDED.into()))?;
            (&mut call.reply)
                .await
                .map_err(|_| Fault::Unknown(ENDED.into()))
        };
        timeout(limit, answer)
            .await
            .unwrap_or_else(|_| Err(Fault::Unknown("it did not answer in time".into())))
    }

    pub async fn notify(&self, method: &str, params: Value) -> Result<(), Fault> {
        self.outgoing
            .send(protocol::notification(method, params))
            .await
            .map_err(|_| Fault::NotSent(ENDED.into()))
    }

    pub async fn close(self) {
        let Self {
            outgoing,
            mut tasks,
            ..
        } = self;
        drop(outgoing);
        let _ = timeout(GRACE, async { while tasks.join_next().await.is_some() {} }).await;
        tasks.shutdown().await;
    }

    fn call(&self, id: u64, cancellable: bool) -> Result<Call<'_>, Fault> {
        let (sender, reply) = oneshot::channel();
        match self.calls.open().as_mut() {
            Some(calls) => calls.insert(id, sender),
            None => return Err(Fault::NotSent(ENDED.into())),
        };
        Ok(Call {
            local: self,
            id,
            cancellable,
            reply,
        })
    }
}

struct Call<'a> {
    local: &'a Local,
    id: u64,
    cancellable: bool,
    reply: oneshot::Receiver<Reply>,
}

impl Drop for Call<'_> {
    fn drop(&mut self) {
        let unanswered = self.local.calls.take(self.id).is_some();
        if unanswered && self.cancellable {
            let params = json!({"requestId": self.id});
            let line = protocol::notification("notifications/cancelled", params);
            let _ = self.local.outgoing.try_send(line);
        }
    }
}

type Waiting = HashMap<u64, oneshot::Sender<Reply>>;

struct Calls(Mutex<Option<Waiting>>);

impl Default for Calls {
    fn default() -> Self {
        Self(Mutex::new(Some(Waiting::new())))
    }
}

impl Calls {
    fn open(&self) -> MutexGuard<'_, Option<Waiting>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take(&self, id: u64) -> Option<oneshot::Sender<Reply>> {
        self.open().as_mut()?.remove(&id)
    }

    fn end(&self) {
        self.open().take();
    }
}

async fn write(mut stdin: ChildStdin, mut queue: mpsc::Receiver<String>) {
    while let Some(mut line) = queue.recv().await {
        line.push('\n');
        if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
            return;
        }
    }
}

struct Reader<R> {
    tree: Tree,
    lines: Lines<R>,
    calls: Arc<Calls>,
    outgoing: mpsc::WeakSender<String>,
    answers_requests: Arc<AtomicBool>,
}

impl<R: AsyncBufRead + Unpin> Reader<R> {
    async fn run(mut self) {
        loop {
            tokio::select! {
                line = self.lines.next() => match line {
                    Some(line) => self.take(&line),
                    None => break,
                },
                _ = self.tree.child.wait() => {
                    self.drain().await;
                    break;
                }
            }
        }
        self.tree.kill();
        self.calls.end();
        let _ = self.tree.child.wait().await;
    }

    async fn drain(&mut self) {
        let deadline = Instant::now() + GRACE;
        while let Ok(Some(line)) = timeout_at(deadline, self.lines.next()).await {
            self.take(&line);
        }
    }

    fn take(&self, line: &[u8]) {
        let Ok(mut message) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        if let Some(method) = message.get("method") {
            if let Some(id) = message.get("id")
                && self.answers_requests.load(Ordering::Relaxed)
                && let Some(outgoing) = self.outgoing.upgrade()
            {
                let _ = outgoing.try_send(answer(id, method));
            }
            return;
        }
        if let Some(id) = message.get("id").and_then(Value::as_u64)
            && let Some(reply) = protocol::reply(&mut message)
            && let Some(call) = self.calls.take(id)
        {
            let _ = call.send(reply);
        }
    }
}

fn answer(id: &Value, method: &Value) -> String {
    if method == "ping" {
        return json!({"jsonrpc": "2.0", "id": id, "result": {}}).to_string();
    }
    let error = json!({"code": METHOD_NOT_FOUND, "message": "not supported"});
    json!({"jsonrpc": "2.0", "id": id, "error": error}).to_string()
}

struct Lines<R> {
    from: R,
    line: Vec<u8>,
    max: usize,
}

impl<R: AsyncBufRead + Unpin> Lines<R> {
    fn new(from: R, max: usize) -> Self {
        Self {
            from,
            line: Vec::new(),
            max,
        }
    }

    async fn next(&mut self) -> Option<Vec<u8>> {
        loop {
            let chunk = self.from.fill_buf().await.ok().filter(|c| !c.is_empty())?;
            let end = chunk.iter().position(|&byte| byte == b'\n');
            let part = &chunk[..end.unwrap_or(chunk.len())];
            if part.len() > self.max - self.line.len() {
                return None;
            }
            self.line.extend_from_slice(part);
            let read = part.len() + usize::from(end.is_some());
            self.from.consume(read);
            if end.is_some() {
                return Some(std::mem::take(&mut self.line));
            }
        }
    }
}
