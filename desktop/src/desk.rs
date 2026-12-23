use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::logs::Logs;
use crate::notices::{Jobs, Notice};
use crate::preferences::Preferences;
use crate::session::Session;

const TICK: Duration = Duration::from_secs(1);
const JOBS_EVERY: u32 = 5;

#[derive(Clone)]
pub struct Desk {
    app: AppHandle,
    file: PathBuf,
    logs: Logs,
    preferences: Arc<Mutex<Preferences>>,
    opened: Arc<Mutex<Vec<String>>>,
}

impl Desk {
    pub fn new(app: AppHandle, data_dir: &Path, logs: Logs) -> Self {
        let file = Preferences::file(data_dir);
        Self {
            app,
            preferences: Arc::new(Mutex::new(Preferences::load(&file))),
            opened: Arc::default(),
            file,
            logs,
        }
    }

    pub fn preferences(&self) -> Preferences {
        *self
            .preferences
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn change(&self, change: impl FnOnce(&mut Preferences)) {
        let mut preferences = self
            .preferences
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        change(&mut preferences);
        if let Err(error) = preferences.save(&self.file) {
            self.logs.note(&format!("settings were not saved: {error}"));
        }
    }

    pub fn stays(&self) -> bool {
        self.preferences().keep_running && self.app.tray_by_id(crate::tray::ID).is_some()
    }

    pub fn open(&self, files: Vec<String>) {
        self.opened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(files);
    }

    pub fn tell(&self, notice: Notice) {
        let watching = self
            .app
            .get_webview_window(crate::WINDOW)
            .is_some_and(|window| window.is_focused().unwrap_or(false));
        if (watching && notice != Notice::NotAdded) || !notice.wanted(self.preferences()) {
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

    pub fn watch(self, session: Session) {
        std::thread::spawn(move || {
            let mut jobs = Jobs::default();
            for tick in 0_u32.. {
                std::thread::sleep(TICK);
                let Some(api) = session.api() else {
                    continue;
                };
                let preferences = self.preferences();
                if !preferences.notify_finished && !preferences.notify_failed {
                    jobs = Jobs::default();
                } else if (!jobs.watching() || tick % JOBS_EVERY == 0)
                    && let Ok(now) = api.jobs()
                {
                    for notice in jobs.news(now) {
                        self.tell(notice);
                    }
                }
                let opened = std::mem::take(
                    &mut *self.opened.lock().unwrap_or_else(PoisonError::into_inner),
                );
                for file in opened {
                    if let Err(error) = api.add(&file) {
                        self.logs
                            .note(&format!("an opened file was not added: {error}"));
                        self.tell(Notice::NotAdded);
                    }
                }
            }
        });
    }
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
    fn only_existing_files_named_after_the_program_are_opened() {
        let folder = std::env::temp_dir().join(format!("lumen-opened-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.md"), "a").unwrap();
        let arguments = ["a.md", "--background", "a.md", "missing.md"].map(String::from);
        assert_eq!(
            files(&arguments, &folder),
            [folder.join("a.md").to_str().unwrap()]
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
