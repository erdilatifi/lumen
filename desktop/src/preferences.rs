use std::io;
use std::path::{Path, PathBuf};

pub const KEEP_RUNNING: &str = "keep-running";
pub const NOTIFY_FINISHED: &str = "notify-finished";
pub const NOTIFY_FAILED: &str = "notify-failed";
pub const NOTIFY_STOPPED: &str = "notify-stopped";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub keep_running: bool,
    pub notify_finished: bool,
    pub notify_failed: bool,
    pub notify_stopped: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            keep_running: false,
            notify_finished: true,
            notify_failed: true,
            notify_stopped: true,
        }
    }
}

impl Preferences {
    pub fn file(data_dir: &Path) -> PathBuf {
        data_dir.join("desktop-settings")
    }

    pub fn load(file: &Path) -> Self {
        let mut chosen = Self::default();
        for line in std::fs::read_to_string(file).unwrap_or_default().lines() {
            if let Some((name, value)) = line.split_once('=')
                && let Ok(value) = value.trim().parse()
                && let Some(field) = chosen.field(name.trim())
            {
                *field = value;
            }
        }
        chosen
    }

    pub fn save(mut self, file: &Path) -> io::Result<()> {
        let mut text = String::new();
        for name in [KEEP_RUNNING, NOTIFY_FINISHED, NOTIFY_FAILED, NOTIFY_STOPPED] {
            if let Some(value) = self.field(name) {
                text.push_str(&format!("{name}={value}\n"));
            }
        }
        std::fs::write(file, text)
    }

    pub fn watches_jobs(self) -> bool {
        self.notify_finished || self.notify_failed
    }

    pub fn field(&mut self, name: &str) -> Option<&mut bool> {
        match name {
            KEEP_RUNNING => Some(&mut self.keep_running),
            NOTIFY_FINISHED => Some(&mut self.notify_finished),
            NOTIFY_FAILED => Some(&mut self.notify_failed),
            NOTIFY_STOPPED => Some(&mut self.notify_stopped),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_choice_is_kept_and_what_was_never_chosen_stays_at_its_default() {
        let file = std::env::temp_dir().join(format!("lumen-preferences-{}", std::process::id()));
        assert_eq!(Preferences::load(&file), Preferences::default());
        assert!(!Preferences::default().keep_running);

        let chosen = Preferences {
            keep_running: true,
            notify_finished: false,
            notify_failed: true,
            notify_stopped: false,
        };
        chosen.save(&file).unwrap();
        assert_eq!(Preferences::load(&file), chosen);

        std::fs::write(&file, "notify-failed=false\nnonsense\nkeep-running=maybe\n").unwrap();
        assert_eq!(
            Preferences::load(&file),
            Preferences {
                notify_failed: false,
                ..Preferences::default()
            }
        );
        let _ = std::fs::remove_file(file);
    }
}
