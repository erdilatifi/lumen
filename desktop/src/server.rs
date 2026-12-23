use std::io::{self, BufRead, BufReader};
use std::net::SocketAddr;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use crate::logs::Logs;

const STOP_LIMIT: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(50);

pub struct Server {
    child: Child,
    address: Receiver<SocketAddr>,
}

impl Server {
    pub fn start(program_dir: &Path, data_dir: &Path, port: u16, log: &Path) -> io::Result<Self> {
        let log = Logs::append(log)?;
        let program = program_dir.join(format!("lumen{}", std::env::consts::EXE_SUFFIX));
        let mut command = Command::new(program);
        command
            .args(["serve", "--supervised", "--host", "127.0.0.1", "--port"])
            .arg(port.to_string())
            .current_dir(program_dir)
            .env("LUMEN_DATA_DIR", data_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(log);
        hide_console(&mut command);
        let mut child = command.spawn()?;
        let (found, address) = channel();
        if let Some(output) = child.stdout.take() {
            std::thread::spawn(move || {
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    if let Ok(address) = line.parse() {
                        let _ = found.send(address);
                    }
                }
            });
        }
        Ok(Self { child, address })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn address(&self) -> Option<SocketAddr> {
        self.address.try_recv().ok()
    }

    pub fn exited(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    pub fn stop(mut self) {
        drop(self.child.stdin.take());
        let asked = Instant::now();
        while !self.exited() && asked.elapsed() < STOP_LIMIT {
            std::thread::sleep(POLL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_: &mut Command) {}
