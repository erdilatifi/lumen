use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::Path;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Url};

use crate::crash;
use crate::desk::Desk;
use crate::guard::Trial;
use crate::logs::Logs;
use crate::notices::Notice;
use crate::pages;
use crate::restarts::Restarts;
use crate::server::{Folders, Server};
use crate::session::Session;

const START_LIMIT: Duration = Duration::from_secs(120);
const TRIAL_START_LIMIT: Duration = Duration::from_secs(15 * 60);
const LEAVE_LIMIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);
const STARTING: Duration = Duration::from_millis(20);
const WATCHING: Duration = Duration::from_millis(500);
const CALM: Duration = Duration::from_secs(5);
pub const LOCAL_PAGE: &str = if cfg!(windows) {
    "http://tauri.localhost/index.html"
} else {
    "tauri://localhost/index.html"
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Signal {
    Stop,
    ServerSilent,
}

pub struct Supervisor {
    signals: Sender<Signal>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Supervisor {
    pub fn start(
        app: AppHandle,
        folders: Folders,
        logs: Logs,
        session: Session,
        desk: Desk,
        trial: Option<Trial>,
    ) -> Self {
        let (signals, received) = channel();
        let keeper = Keeper {
            app,
            folders,
            logs,
            session,
            desk,
            trial,
            signals: signals.clone(),
            received,
        };
        let thread = std::thread::spawn(move || keeper.run());
        Self {
            signals,
            thread: Mutex::new(Some(thread)),
        }
    }

    pub fn stop(&self) {
        let _ = self.signals.send(Signal::Stop);
        if let Ok(mut thread) = self.thread.lock()
            && let Some(thread) = thread.take()
        {
            let _ = thread.join();
        }
    }
}

struct Keeper {
    app: AppHandle,
    folders: Folders,
    logs: Logs,
    session: Session,
    desk: Desk,
    trial: Option<Trial>,
    signals: Sender<Signal>,
    received: Receiver<Signal>,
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
            if self.trial.as_ref().is_some_and(Trial::failed) {
                self.logs.note("the new version failed its first start");
                self.app.exit(1);
                return;
            }
            if !restarts.allow(ran) {
                break;
            }
            self.leave_web_app();
            if !left_server_page(&self.session, &self.received, LEAVE_LIMIT) {
                return;
            }
        }
        self.logs.note("gave up");
        self.show_failure();
        self.desk.tell(Notice::Stopped);
    }

    fn keep_one_server(&self) -> Option<Duration> {
        let port_file = self.folders.data.join("desktop-port");
        let log = self.logs.server();
        let signals = self.signals.clone();
        let started = Server::start(
            &self.folders,
            free_saved_port(&port_file),
            &log,
            move || {
                let _ = signals.send(Signal::ServerSilent);
            },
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
        let mut wait = STARTING;
        loop {
            let received = self.received.recv_timeout(wait);
            if stops(received) {
                server.stop();
                return None;
            }
            wait = next_wait(wait, received.is_ok(), ready.is_some());
            if ready.is_none() {
                if let Some(address) = server.address() {
                    ready = Some(Instant::now());
                    self.logs
                        .note(&format!("server listening http://{address}"));
                    let _ = std::fs::write(&port_file, address.port().to_string());
                    self.session.open(address, server.secret());
                    self.desk.wake();
                    self.show_web_app(address);
                } else if launched.elapsed() > self.start_limit() {
                    self.logs.note("server did not listen in time");
                    server.stop();
                    return Some(Duration::ZERO);
                }
            }
            if let Some(status) = server.ended() {
                self.logs.note("server exited");
                let what = format!("the server stopped by itself, {status}");
                let _ = crash::write(&self.folders.data, "lumen-server", &what);
                return Some(ready.map_or(Duration::ZERO, |ready| ready.elapsed()));
            }
        }
    }

    fn start_limit(&self) -> Duration {
        if self.trial.as_ref().is_some_and(Trial::undecided) {
            TRIAL_START_LIMIT
        } else {
            START_LIMIT
        }
    }

    fn show_web_app(&self, address: SocketAddr) {
        self.navigate(move |current| pages::web_app(address, current.as_ref()));
    }

    fn leave_web_app(&self) {
        self.navigate(|current| pages::parked(&Url::parse(LOCAL_PAGE).ok()?, &current?));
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

fn stops(received: Result<Signal, RecvTimeoutError>) -> bool {
    !matches!(
        received,
        Ok(Signal::ServerSilent) | Err(RecvTimeoutError::Timeout)
    )
}

fn next_wait(wait: Duration, signalled: bool, ready: bool) -> Duration {
    if !ready {
        STARTING
    } else if signalled {
        POLL
    } else {
        (wait * 2).clamp(WATCHING, CALM)
    }
}

fn left_server_page(session: &Session, received: &Receiver<Signal>, limit: Duration) -> bool {
    let asked = Instant::now();
    while session.shows_server_page() && asked.elapsed() < limit {
        if stops(received.recv_timeout(POLL)) {
            return false;
        }
    }
    true
}

fn free_saved_port(file: &Path) -> u16 {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| text.parse().ok())
        .filter(|port| TcpListener::bind((Ipv4Addr::LOCALHOST, *port)).is_ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_looks_often_while_the_server_starts_and_rarely_afterwards() {
        assert!(next_wait(STARTING, false, false) <= Duration::from_millis(20));
        assert!(next_wait(STARTING, false, true) >= Duration::from_millis(500));
    }

    #[test]
    fn the_next_server_waits_until_the_window_has_left_the_stopped_one() {
        let session = Session::default();
        let (stop, stopped) = channel();
        let server = Url::parse("http://127.0.0.1:7700/").unwrap();
        let local = Url::parse("http://tauri.localhost/index.html?back=%2F").unwrap();
        session.loading(&server);
        session.loaded(&server);
        let window = session.clone();
        let parking = local.clone();
        let loads = std::thread::spawn(move || {
            window.loading(&parking);
            std::thread::sleep(3 * POLL);
            window.loaded(&parking);
        });
        let asked = Instant::now();
        assert!(left_server_page(&session, &stopped, LEAVE_LIMIT));
        assert!(asked.elapsed() >= 3 * POLL && !session.shows_server_page());
        loads.join().unwrap();

        session.loading(&server);
        let asked = Instant::now();
        stop.send(Signal::ServerSilent).unwrap();
        stop.send(Signal::Stop).unwrap();
        assert!(!left_server_page(&session, &stopped, LEAVE_LIMIT));
        assert!(asked.elapsed() < LEAVE_LIMIT);
    }

    #[test]
    fn a_running_server_is_looked_at_rarely_until_its_output_ends() {
        let mut wait = POLL;
        for _ in 0..10 {
            wait = next_wait(wait, false, true);
        }
        assert_eq!(wait, CALM);
        assert_eq!(next_wait(wait, true, true), POLL);
        assert_eq!(next_wait(wait, true, false), STARTING);
        assert!(!stops(Ok(Signal::ServerSilent)));
        assert!(!stops(Err(RecvTimeoutError::Timeout)));
        assert!(stops(Ok(Signal::Stop)));
        assert!(stops(Err(RecvTimeoutError::Disconnected)));
    }
}
