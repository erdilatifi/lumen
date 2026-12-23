use std::future::Future;
use std::io::BufRead;
use std::time::Duration;

use anyhow::{Context, Result};
use lumen_server::api::guard::StartSecret;

const SUPERVISED_STOP_LIMIT: Duration = Duration::from_secs(5);

pub struct RemainingInput(());

pub fn read(secret_expected: bool) -> Result<(Option<StartSecret>, RemainingInput)> {
    let secret = secret_expected
        .then(|| read_secret(std::io::stdin().lock()))
        .transpose()?;
    Ok((secret, RemainingInput(())))
}

fn read_secret(input: impl BufRead) -> Result<StartSecret> {
    let mut line = String::new();
    input
        .take(1024)
        .read_line(&mut line)
        .context("cannot read the start secret from standard input")?;
    StartSecret::new(line.trim_end_matches(['\r', '\n'])).context(
        "--secret-stdin needs one line of 32 to 256 printable ASCII characters without spaces on standard input",
    )
}

impl RemainingInput {
    pub fn stop_when_closed(self) -> impl Future<Output = ()> + Send + 'static {
        let (closed, wait) = tokio::sync::oneshot::channel::<()>();
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            let _ = closed.send(());
            std::thread::sleep(SUPERVISED_STOP_LIMIT);
            std::process::exit(0);
        });
        async {
            let _ = wait.await;
        }
    }
}
