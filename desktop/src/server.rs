use std::io::{self, BufRead, BufReader, Read};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use crate::logs::Logs;
use crate::session::Secret;

const STOP_LIMIT: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(50);

#[derive(Clone)]
pub struct Folders {
    pub program: PathBuf,
    pub shipped: PathBuf,
    pub data: PathBuf,
}

pub struct Server {
    child: Child,
    address: Receiver<SocketAddr>,
    secret: Secret,
}

impl Server {
    pub fn start(
        folders: &Folders,
        port: u16,
        log: &Path,
        silent: impl FnOnce() + Send + 'static,
    ) -> io::Result<Self> {
        let log = Logs::append(log)?;
        #[cfg(unix)]
        let _ = log.try_lock();
        let secret = Secret::new()?;
        let mut child = command(folders, port)?.stderr(log).spawn()?;
        if let Some(input) = child.stdin.as_mut() {
            secret.write_line(input)?;
        }
        let (found, address) = channel();
        if let Some(output) = child.stdout.take() {
            std::thread::spawn(move || {
                read_addresses(output, &found);
                silent();
            });
        }
        Ok(Self {
            child,
            address,
            secret,
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn address(&self) -> Option<SocketAddr> {
        self.address.try_recv().ok()
    }

    pub fn secret(&self) -> Secret {
        self.secret.clone()
    }

    pub fn ended(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().ok().flatten()
    }

    pub fn stop(mut self) {
        drop(self.child.stdin.take());
        let asked = Instant::now();
        while self.ended().is_none() && asked.elapsed() < STOP_LIMIT {
            std::thread::sleep(POLL);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_addresses(output: impl Read, found: &Sender<SocketAddr>) {
    for line in BufReader::new(output).lines().map_while(Result::ok) {
        if let Ok(address) = line.parse() {
            let _ = found.send(address);
        }
    }
}

pub fn lumen(folders: &Folders) -> io::Result<Command> {
    let program = folders
        .program
        .join(format!("lumen{}", std::env::consts::EXE_SUFFIX));
    let mut command = Command::new(program);
    command
        .current_dir(&folders.shipped)
        .env("LUMEN_DATA_DIR", std::path::absolute(&folders.data)?);
    hide_console(&mut command);
    Ok(command)
}

fn command(folders: &Folders, port: u16) -> io::Result<Command> {
    let mut command = lumen(folders)?;
    command
        .args([
            "serve",
            "--supervised",
            "--secret-stdin",
            "--host",
            "127.0.0.1",
            "--port",
        ])
        .arg(port.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    Ok(command)
}

#[cfg(windows)]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_: &mut Command) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders(data: &str) -> Folders {
        Folders {
            program: "programs".into(),
            shipped: "shipped".into(),
            data: data.into(),
        }
    }

    #[test]
    fn a_data_folder_given_relative_to_the_window_is_the_same_folder_for_the_server() {
        let command = command(&folders("data"), 0).unwrap();
        let given = command
            .get_envs()
            .find(|(name, _)| *name == "LUMEN_DATA_DIR")
            .and_then(|(_, value)| value);
        let meant = std::env::current_dir().unwrap().join("data");
        assert_eq!(given, Some(meant.as_os_str()));
    }

    #[test]
    fn the_server_starts_among_the_files_shipped_with_it() {
        let command = command(&folders("data"), 0).unwrap();
        assert_eq!(command.get_current_dir(), Some(Path::new("shipped")));
        assert_eq!(
            Path::new(command.get_program()).parent(),
            Some(Path::new("programs"))
        );
    }

    #[test]
    fn the_server_is_told_to_read_the_secret_from_its_input() {
        let command = command(&folders("data"), 7700).unwrap();
        let arguments: Vec<_> = command.get_args().collect();
        assert_eq!(
            arguments,
            [
                "serve",
                "--supervised",
                "--secret-stdin",
                "--host",
                "127.0.0.1",
                "--port",
                "7700"
            ]
        );
    }

    #[test]
    fn the_address_is_found_between_other_lines_and_reading_ends_with_the_output() {
        let (found, addresses) = channel();
        read_addresses(&b"starting\n127.0.0.1:7700\nready\n"[..], &found);
        assert_eq!(addresses.try_recv(), Ok("127.0.0.1:7700".parse().unwrap()));
        assert!(addresses.try_recv().is_err());
    }
}
