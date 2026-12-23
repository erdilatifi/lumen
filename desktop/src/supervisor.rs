use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Url};

use crate::logs::Logs;
use crate::pages;
use crate::restarts::Restarts;
use crate::server::Server;
use crate::session::Session;

const START_LIMIT: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(100);
const LOCAL_PAGE: &str = if cfg!(windows) {
    "http://tauri.localhost/index.html"
} else {
    "tauri://localhost/index.html"
};

pub struct Supervisor {
    stop: Sender<()>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Supervisor {
    pub fn start(
        app: AppHandle,
        program_dir: PathBuf,
        data_dir: PathBuf,
        logs: Logs,
        session: Session,
    ) -> Self {
        let (stop, stopped) = channel();
        let keeper = Keeper {
            app,
            program_dir,
            data_dir,
            logs,
            session,
            stopped,
        };
        let thread = std::thread::spawn(move || keeper.run());
        Self {
            stop,
            thread: Mutex::new(Some(thread)),
        }
    }

    pub fn stop(&self) {
        let _ = self.stop.send(());
        if let Ok(mut thread) = self.thread.lock()
            && let Some(thread) = thread.take()
        {
            let _ = thread.join();
        }
    }
}

struct Keeper {
    app: AppHandle,
    program_dir: PathBuf,
    data_dir: PathBuf,
    logs: Logs,
    session: Session,
    stopped: Receiver<()>,
}

impl Keeper {
    fn run(self) {
        let mut restarts = Restarts::default();
        loop {
            let ran = self.keep_one_server();
            self.session.close();
            let Some(ran) = ran else {
                return;
            };
            if !restarts.allow(ran) {
                break;
            }
        }
        self.logs.note("gave up");
        self.show_failure();
    }

    fn keep_one_server(&self) -> Option<Duration> {
        let port_file = self.data_dir.join("desktop-port");
        let log = self.logs.server();
        let started = Server::start(
            &self.program_dir,
            &self.data_dir,
            free_saved_port(&port_file),
            &log,
        );
        let mut server = match started {
            Ok(server) => server,
            Err(error) => {
                self.logs.note(&format!("server did not start: {error}"));
                return Some(Duration::ZERO);
            }
        };
        self.logs
            .note(&format!("server started pid={}", server.pid()));
        let launched = Instant::now();
        let mut ready = None::<Instant>;
        loop {
            if self.stopped.recv_timeout(POLL) != Err(RecvTimeoutError::Timeout) {
                server.stop();
                return None;
            }
            if ready.is_none() {
                if let Some(address) = server.address() {
                    ready = Some(Instant::now());
                    self.logs
                        .note(&format!("server listening http://{address}"));
                    let _ = std::fs::write(&port_file, address.port().to_string());
                    self.session.open(address, server.secret());
                    self.show_web_app(address);
                } else if launched.elapsed() > START_LIMIT {
                    self.logs.note("server did not listen in time");
                    server.stop();
                    return Some(Duration::ZERO);
                }
            }
            if server.exited() {
                self.logs.note("server exited");
                return Some(ready.map_or(Duration::ZERO, |ready| ready.elapsed()));
            }
        }
    }

    fn show_web_app(&self, address: SocketAddr) {
        self.navigate(move |current| {
            let root = Url::parse(&pages::origin(address)).ok()?;
            Some(match current {
                Some(mut current) if current.origin() == root.origin() => {
                    current.set_fragment(None);
                    current
                }
                _ => root,
            })
        });
    }

    fn show_failure(&self) {
        let log = self.logs.server().display().to_string();
        self.navigate(move |_| {
            let mut page = Url::parse(LOCAL_PAGE).ok()?;
            page.query_pairs_mut().append_pair("log", &log);
            Some(page)
        });
    }

    fn navigate(&self, target: impl FnOnce(Option<Url>) -> Option<Url> + Send + 'static) {
        let app = self.app.clone();
        let _ = self.app.run_on_main_thread(move || {
            if let Some(window) = app.get_webview_window(crate::WINDOW)
                && let Some(url) = target(window.url().ok())
            {
                let _ = window.navigate(url);
            }
        });
    }
}

fn free_saved_port(file: &Path) -> u16 {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| text.parse().ok())
        .filter(|port| TcpListener::bind((Ipv4Addr::LOCALHOST, *port)).is_ok())
        .unwrap_or(0)
}
