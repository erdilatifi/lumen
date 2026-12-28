use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::session::Secret;

pub const PATIENCE: Duration = Duration::from_secs(15);

const POLL: Duration = Duration::from_millis(50);
const ANSWER: Duration = Duration::from_secs(2);
const LARGEST: u64 = 16 * 1024 * 1024;
const TAKEN: u8 = b'+';

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Start {
    pub arguments: Vec<String>,
    pub folder: String,
}

impl Start {
    pub fn of_this_process() -> Self {
        Self {
            arguments: std::env::args_os()
                .map(|argument| argument.to_string_lossy().into_owned())
                .collect(),
            folder: std::env::current_dir()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        }
    }
}

pub enum Claim {
    First(Instance),
    HandedOver,
    Unanswered,
}

#[derive(Serialize, Deserialize)]
struct Address {
    port: u16,
    process: u32,
    secret: Secret,
}

#[derive(Clone)]
pub struct Instance(Arc<Held>);

struct Held {
    lock: File,
    place: PathBuf,
    listener: TcpListener,
    secret: Secret,
    leaving: AtomicBool,
}

pub fn claim(folder: &Path, start: &Start, patience: Duration) -> io::Result<Claim> {
    std::fs::create_dir_all(folder)?;
    let lock = private()
        .create(true)
        .truncate(false)
        .open(folder.join("instance.lock"))?;
    let place = folder.join("instance.json");
    let began = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Instance::first(lock, place).map(Claim::First),
            Err(TryLockError::Error(error)) => return Err(error),
            Err(TryLockError::WouldBlock) => {}
        }
        if hand_over(&place, start).is_ok() {
            return Ok(Claim::HandedOver);
        }
        if began.elapsed() >= patience {
            return Ok(Claim::Unanswered);
        }
        std::thread::sleep(POLL);
    }
}

impl Instance {
    fn first(lock: File, place: PathBuf) -> io::Result<Self> {
        remove(&place)?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let secret = Secret::new()?;
        let address = Address {
            port: listener.local_addr()?.port(),
            process: std::process::id(),
            secret: secret.clone(),
        };
        private()
            .create_new(true)
            .open(&place)?
            .write_all(&serde_json::to_vec(&address)?)?;
        Ok(Self(Arc::new(Held {
            lock,
            place,
            listener,
            secret,
            leaving: AtomicBool::new(false),
        })))
    }

    pub fn listen(&self, started: impl Fn(Start) + Send + Sync + 'static) {
        let held = self.0.clone();
        let started = Arc::new(started);
        std::thread::spawn(move || {
            loop {
                let Ok((caller, _)) = held.listener.accept() else {
                    std::thread::sleep(POLL);
                    continue;
                };
                let (held, started) = (held.clone(), started.clone());
                std::thread::spawn(move || {
                    if let Ok(start) = held.take(&caller) {
                        started(start);
                    }
                });
            }
        });
    }

    pub fn refuse(&self) {
        self.0.leaving.store(true, Ordering::SeqCst);
    }

    pub fn release(&self) {
        self.refuse();
        let _ = remove(&self.0.place);
        let _ = self.0.lock.unlock();
    }
}

impl Held {
    fn take(&self, caller: &TcpStream) -> io::Result<Start> {
        caller.set_read_timeout(Some(ANSWER))?;
        let mut caller = caller;
        let mut given = [0; Secret::LINE];
        caller.read_exact(&mut given)?;
        if !self.secret.is_line(&given) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut told = String::new();
        BufReader::new(caller.take(LARGEST)).read_line(&mut told)?;
        let start = serde_json::from_str(&told)?;
        if self.leaving.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::ConnectionRefused.into());
        }
        caller.write_all(&[TAKEN])?;
        Ok(start)
    }
}

fn hand_over(place: &Path, start: &Start) -> io::Result<()> {
    let address: Address = serde_json::from_slice(&std::fs::read(place)?)?;
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, address.port));
    let mut first = TcpStream::connect_timeout(&at, ANSWER)?;
    first.set_read_timeout(Some(ANSWER))?;
    first.set_write_timeout(Some(ANSWER))?;
    let_come_forward(address.process);
    address.secret.write_line(&first)?;
    let mut told = serde_json::to_vec(start)?;
    told.push(b'\n');
    first.write_all(&told)?;
    let mut answer = [0];
    first.read_exact(&mut answer)?;
    if answer == [TAKEN] {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

#[cfg(windows)]
fn let_come_forward(process: u32) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn AllowSetForegroundWindow(process: u32) -> i32;
    }
    unsafe { AllowSetForegroundWindow(process) };
}

#[cfg(not(windows))]
fn let_come_forward(_process: u32) {}

fn private() -> OpenOptions {
    let mut options = File::options();
    options.read(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

fn remove(file: &Path) -> io::Result<()> {
    match std::fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;

    const SOON: Duration = Duration::from_secs(5);
    const AT_ONCE: Duration = Duration::ZERO;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("lumen-instance-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            Self(folder)
        }

        fn claim(&self, patience: Duration) -> Claim {
            claim(&self.0, &opening("a|b \"ü\"\n.md"), patience).unwrap()
        }

        fn first(&self) -> Instance {
            match self.claim(AT_ONCE) {
                Claim::First(instance) => instance,
                _ => panic!("another instance holds {}", self.0.display()),
            }
        }

        fn address(&self) -> Address {
            serde_json::from_slice(&std::fs::read(self.0.join("instance.json")).unwrap()).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn opening(file: &str) -> Start {
        Start {
            arguments: vec!["lumen-desktop".into(), file.into(), String::new()],
            folder: "/some where/else".into(),
        }
    }

    fn heard(instance: &Instance) -> Receiver<Start> {
        let (tell, told) = channel();
        instance.listen(move |start| tell.send(start).unwrap());
        told
    }

    #[test]
    fn a_second_start_hands_its_files_and_folder_to_the_first() {
        let folder = Folder::new("second");
        let first = folder.first();
        let told = heard(&first);
        for _ in 0..2 {
            assert!(matches!(folder.claim(SOON), Claim::HandedOver));
            assert_eq!(told.recv_timeout(SOON).unwrap(), opening("a|b \"ü\"\n.md"));
        }
    }

    #[test]
    fn a_second_start_waits_for_a_first_that_is_still_starting() {
        let folder = Folder::new("starting");
        let first = folder.first();
        std::thread::scope(|scope| {
            let second = scope.spawn(|| folder.claim(SOON));
            std::thread::sleep(POLL * 4);
            let told = heard(&first);
            assert!(matches!(second.join().unwrap(), Claim::HandedOver));
            assert!(told.recv_timeout(SOON).is_ok());
        });
    }

    #[test]
    fn a_program_without_the_secret_is_not_heard() {
        let folder = Folder::new("stranger");
        let first = folder.first();
        let told = heard(&first);
        let mut stranger =
            TcpStream::connect((Ipv4Addr::LOCALHOST, folder.address().port)).unwrap();
        Secret::new().unwrap().write_line(&stranger).unwrap();
        let _ = writeln!(
            stranger,
            "{}",
            serde_json::to_string(&opening("a.md")).unwrap()
        );
        assert!(stranger.read_exact(&mut [0]).is_err());
        assert!(told.recv_timeout(POLL * 4).is_err());
    }

    #[test]
    fn what_a_crashed_instance_left_does_not_block_the_next_start() {
        let folder = Folder::new("crashed");
        let left = Address {
            port: 9,
            process: 1,
            secret: Secret::new().unwrap(),
        };
        std::fs::create_dir_all(&folder.0).unwrap();
        std::fs::write(folder.0.join("instance.lock"), "").unwrap();
        std::fs::write(
            folder.0.join("instance.json"),
            serde_json::to_vec(&left).unwrap(),
        )
        .unwrap();
        let _first = folder.first();
        assert_ne!(folder.address().port, 9);
    }

    #[test]
    fn a_start_while_the_first_closes_becomes_the_next_first() {
        let folder = Folder::new("closing");
        let first = folder.first();
        let told = heard(&first);
        first.refuse();
        std::thread::scope(|scope| {
            let next = scope.spawn(|| folder.claim(SOON));
            std::thread::sleep(POLL * 4);
            assert!(!next.is_finished());
            first.release();
            assert!(matches!(next.join().unwrap(), Claim::First(_)));
        });
        assert!(told.try_recv().is_err());
    }

    #[test]
    fn a_first_that_never_answers_is_not_joined_by_a_second() {
        let folder = Folder::new("silent");
        let _first = folder.first();
        assert!(matches!(folder.claim(AT_ONCE), Claim::Unanswered));
    }

    #[cfg(unix)]
    #[test]
    fn only_the_same_person_can_read_the_secret() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new("private");
        std::fs::create_dir_all(&folder.0).unwrap();
        let place = folder.0.join("instance.json");
        std::fs::write(&place, "left").unwrap();
        std::fs::set_permissions(&place, PermissionsExt::from_mode(0o644)).unwrap();
        let _first = folder.first();
        let mode = std::fs::metadata(place).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
