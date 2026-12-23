use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::api::Api;
use crate::logs::Logs;
use crate::notices::{Jobs, Notice};
use crate::preferences::Preferences;
use crate::presence::{Place, Presence};
use crate::session::Session;

const BUSY: Duration = Duration::from_secs(5);
const IDLE: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct Desk {
    app: AppHandle,
    file: PathBuf,
    logs: Logs,
    preferences: Arc<Mutex<Preferences>>,
    opened: Arc<Mutex<Vec<String>>>,
    focused: Arc<AtomicBool>,
    presence: Arc<Presence>,
    wake: Sender<()>,
}

impl Desk {
    pub fn new(app: AppHandle, data_dir: &Path, logs: Logs) -> (Self, Receiver<()>) {
        let file = Preferences::file(data_dir);
        let (wake, woken) = channel();
        let desk = Self {
            app,
            preferences: Arc::new(Mutex::new(Preferences::load(&file))),
            opened: Arc::default(),
            focused: Arc::default(),
            presence: Arc::default(),
            wake,
            file,
            logs,
        };
        (desk, woken)
    }

    pub fn preferences(&self) -> Preferences {
        *self
            .preferences
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn choose(&self, name: &str, on: bool) -> bool {
        let mut preferences = self
            .preferences
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Err(error) = preferences.choose(name, on, &self.file) {
            self.logs.note(&format!("settings were not saved: {error}"));
        }
        self.wake();
        preferences.is_on(name)
    }

    pub fn stays(&self) -> bool {
        self.presence.stays(self.preferences().keep_running)
    }

    pub fn put_away(&self) {
        self.move_to(self.presence.put_away());
    }

    pub fn tray_seen(&self, seen: bool) {
        if let Some(place) = self.presence.tray_seen(seen) {
            self.move_to(place);
        }
    }

    pub fn came_back(&self) {
        self.presence.came_back();
    }

    fn move_to(&self, place: Place) {
        if let Some(window) = self.app.get_webview_window(crate::WINDOW) {
            let _ = match place {
                Place::Hidden => window.hide(),
                Place::Minimised => window.minimize().and_then(|()| window.show()),
            };
        }
    }

    pub fn open(&self, files: Vec<String>) {
        if files.is_empty() {
            return;
        }
        self.opened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(files);
        self.wake();
    }

    pub fn wake(&self) {
        let _ = self.wake.send(());
    }

    pub fn focused(&self, focused: bool) {
        self.focused.store(focused, Ordering::SeqCst);
        if focused {
            self.came_back();
        }
    }

    pub fn tell(&self, notice: Notice) {
        if !notice.wanted(self.focused.load(Ordering::SeqCst), self.preferences()) {
            return;
        }
        let shown = self
            .app
            .notification()
            .builder()
            .title("Lumen")
            .body(notice.words())
            .show();
        if let Err(error) = shown {
            self.logs.note(&format!("no notification: {error}"));
        }
    }

    pub fn watch(self, session: Session, woken: Receiver<()>) {
        std::thread::spawn(move || {
            let mut jobs = Jobs::default();
            loop {
                let api = session.api();
                if let Some(api) = &api {
                    self.look(api, &mut jobs);
                    if self.add_opened(api) {
                        self.look(api, &mut jobs);
                    }
                }
                let ended = match pause(api.is_some(), self.preferences(), jobs.running()) {
                    Some(pause) => woken.recv_timeout(pause) == Err(RecvTimeoutError::Disconnected),
                    None => woken.recv().is_err(),
                };
                if ended {
                    return;
                }
            }
        });
    }

    fn look(&self, api: &Api, jobs: &mut Jobs) {
        if !self.preferences().watches_jobs() {
            *jobs = Jobs::default();
        } else if let Ok(now) = api.jobs() {
            for notice in jobs.news(now) {
                self.tell(notice);
            }
        }
    }

    fn add_opened(&self, api: &Api) -> bool {
        let opened =
            std::mem::take(&mut *self.opened.lock().unwrap_or_else(PoisonError::into_inner));
        for file in &opened {
            if let Err(error) = api.add(file) {
                self.logs
                    .note(&format!("an opened file was not added: {error}"));
                self.tell(Notice::NotAdded);
            }
        }
        !opened.is_empty()
    }
}

fn pause(serving: bool, preferences: Preferences, running: bool) -> Option<Duration> {
    (serving && preferences.watches_jobs()).then_some(if running { BUSY } else { IDLE })
}

pub fn files(arguments: &[String], folder: &Path) -> Vec<String> {
    arguments
        .iter()
        .skip(1)
        .filter(|argument| !argument.starts_with("--"))
        .map(|argument| folder.join(argument))
        .filter(|path| path.exists())
        .filter_map(|path| path.to_str().map(str::to_string))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_wakes_up_without_a_server_or_with_job_notices_switched_off() {
        let chosen = Preferences::default();
        assert_eq!(pause(true, chosen, true), Some(BUSY));
        assert_eq!(pause(true, chosen, false), Some(IDLE));
        assert_eq!(pause(false, chosen, true), None);
        let quiet = Preferences {
            notify_finished: false,
            notify_failed: false,
            ..chosen
        };
        assert_eq!(pause(true, quiet, true), None);
    }

    #[test]
    fn only_existing_files_named_after_the_program_are_opened() {
        let folder = std::env::temp_dir().join(format!("lumen-opened-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.md"), "a").unwrap();
        std::fs::write(folder.join("--background"), "b").unwrap();
        let arguments = ["a.md", "--background", "a.md", "missing.md"].map(String::from);
        assert_eq!(
            files(&arguments, &folder),
            [folder.join("a.md").to_str().unwrap()]
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
