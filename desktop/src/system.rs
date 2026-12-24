use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::rollback::lasting_place;

pub const IN_BACKGROUND: &str = "--background";

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_ONCE_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce";
const RESUME: &str = "LumenUpdate";
const LONGEST_RUN_ONCE: usize = 260;
const OPEN_KEY: &str = r"HKCU\Software\Classes\Applications\lumen-desktop.exe";
const KINDS: [(&str, &str); 6] = [
    ("md", "text/markdown"),
    ("txt", "text/plain"),
    ("pdf", "application/pdf"),
    ("html", "text/html"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    ("rs", "text/rust"),
];

#[derive(Clone, Copy)]
pub enum Offer {
    AtLogin,
    UnderOpenWith,
}

impl Offer {
    pub fn possible() -> bool {
        cfg!(any(windows, target_os = "linux"))
    }

    pub fn is_on(self) -> bool {
        if cfg!(windows) {
            let key = match self {
                Self::AtLogin => ["query", RUN_KEY, "/v", "Lumen"].to_vec(),
                Self::UnderOpenWith => ["query", OPEN_KEY].to_vec(),
            };
            reg(&key).is_ok()
        } else {
            linux_file(self).is_some_and(|file| file.exists())
        }
    }

    pub fn set(self, on: bool, program: &Path) -> io::Result<()> {
        if cfg!(windows) {
            for change in windows_changes(self, on, program) {
                reg(&change.iter().map(String::as_str).collect::<Vec<_>>())?;
            }
            return Ok(());
        }
        let file = linux_file(self).ok_or_else(|| io::Error::other("there is no home folder"))?;
        if !on {
            return std::fs::remove_file(file);
        }
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(file, linux_entry(self, program))
    }
}

pub fn program() -> io::Result<PathBuf> {
    let variable = |name| {
        std::env::var_os(name)
            .filter(|_| cfg!(target_os = "linux"))
            .map(PathBuf::from)
    };
    Ok(lasting(
        std::env::current_exe()?,
        variable("APPIMAGE"),
        variable("APPDIR"),
    ))
}

fn lasting(program: PathBuf, image: Option<PathBuf>, unpacked: Option<PathBuf>) -> PathBuf {
    let ours = unpacked.is_none_or(|folder| program.starts_with(folder));
    image.filter(|_| ours).map_or(program, lasting_place)
}

pub fn run_at_next_login(command: Option<(&Path, &str, &Path)>) -> io::Result<()> {
    if !cfg!(windows) {
        return Ok(());
    }
    let Some((program, argument, folder)) = command else {
        return reg(&["delete", RUN_ONCE_KEY, "/v", RESUME, "/f"]);
    };
    let line = login_line(program, argument, folder)?;
    reg(&["add", RUN_ONCE_KEY, "/v", RESUME, "/d", &line, "/f"])
}

fn login_line(program: &Path, argument: &str, folder: &Path) -> io::Result<String> {
    let folder: PathBuf = folder.components().collect();
    let line = format!(
        "\"{}\" {argument} \"{}\"",
        program.display(),
        folder.display()
    );
    if line.encode_utf16().count() > LONGEST_RUN_ONCE {
        return Err(io::Error::other(
            "the path of the data folder is too long to finish an update after a power cut",
        ));
    }
    Ok(line)
}

fn windows_changes(offer: Offer, on: bool, program: &Path) -> Vec<Vec<String>> {
    let words = |words: &[&str]| words.iter().map(|word| word.to_string()).collect();
    let program = program.display();
    match (offer, on) {
        (Offer::AtLogin, true) => {
            let line = format!("\"{program}\" {IN_BACKGROUND}");
            vec![words(&["add", RUN_KEY, "/v", "Lumen", "/d", &line, "/f"])]
        }
        (Offer::AtLogin, false) => vec![words(&["delete", RUN_KEY, "/v", "Lumen", "/f"])],
        (Offer::UnderOpenWith, true) => {
            let line = format!("\"{program}\" \"%1\"");
            let command = format!(r"{OPEN_KEY}\shell\open\command");
            let types = format!(r"{OPEN_KEY}\SupportedTypes");
            let mut changes = vec![words(&["add", &command, "/ve", "/d", &line, "/f"])];
            for (extension, _) in KINDS {
                changes.push(words(&[
                    "add",
                    &types,
                    "/v",
                    &format!(".{extension}"),
                    "/f",
                ]));
            }
            changes
        }
        (Offer::UnderOpenWith, false) => vec![words(&["delete", OPEN_KEY, "/f"])],
    }
}

fn linux_file(offer: Offer) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let folder = |name: &str, fallback: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|home| home.join(fallback)))
    };
    match offer {
        Offer::AtLogin => {
            Some(folder("XDG_CONFIG_HOME", ".config")?.join("autostart/lumen.desktop"))
        }
        Offer::UnderOpenWith => {
            Some(folder("XDG_DATA_HOME", ".local/share")?.join("applications/lumen-open.desktop"))
        }
    }
}

fn linux_entry(offer: Offer, program: &Path) -> String {
    let program = program
        .display()
        .to_string()
        .replace('\\', r"\\")
        .replace('"', r#"\""#)
        .replace('%', "%%");
    let rest = match offer {
        Offer::AtLogin => format!("Exec=\"{program}\" {IN_BACKGROUND}\n"),
        Offer::UnderOpenWith => {
            let types: String = KINDS.iter().map(|(_, kind)| format!("{kind};")).collect();
            format!("Exec=\"{program}\" %F\nNoDisplay=true\nMimeType={types}\n")
        }
    };
    format!("[Desktop Entry]\nType=Application\nName=Lumen\n{rest}")
}

fn reg(arguments: &[&str]) -> io::Result<()> {
    let mut command = Command::new("reg");
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    if command.status()?.success() {
        Ok(())
    } else {
        Err(io::Error::other("the registry refused the change"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_appimage_is_saved_by_its_file_and_not_by_where_it_is_mounted() {
        let mounted = PathBuf::from("/tmp/.mount_Lumenx/usr/bin/lumen-desktop");
        let installed = PathBuf::from("/usr/bin/lumen-desktop");
        let image = || Some(PathBuf::from("/home/me/Lumen.AppImage"));
        let folder = || Some(PathBuf::from("/tmp/.mount_Lumenx"));
        assert_eq!(
            lasting(mounted.clone(), image(), folder()),
            image().unwrap()
        );
        let first = Some(PathBuf::from("/home/me/Lumen.AppImage.new-version"));
        assert_eq!(lasting(mounted.clone(), first, folder()), image().unwrap());
        assert_eq!(lasting(mounted, image(), None), image().unwrap());
        assert_eq!(lasting(installed.clone(), None, None), installed);
        assert_eq!(lasting(installed.clone(), image(), folder()), installed);
    }

    #[test]
    fn starting_with_the_computer_starts_in_the_background_and_is_fully_undone() {
        let program = Path::new(r"C:\Program Files\Lumen\lumen-desktop.exe");
        let on = windows_changes(Offer::AtLogin, true, program);
        assert_eq!(
            on[0][5],
            r#""C:\Program Files\Lumen\lumen-desktop.exe" --background"#
        );
        let off = windows_changes(Offer::AtLogin, false, program);
        assert_eq!(off[0][..4], ["delete", RUN_KEY, "/v", "Lumen"]);
        assert!(
            linux_entry(Offer::AtLogin, Path::new("/opt/100% \"x\"/lumen"))
                .contains("Exec=\"/opt/100%% \\\"x\\\"/lumen\" --background\n")
        );
    }

    #[test]
    fn a_login_line_that_windows_would_not_run_is_refused() {
        let guard = Path::new("lumen-guard.exe");
        assert_eq!(
            login_line(guard, "--guard-update", Path::new("my data/")).unwrap(),
            r#""lumen-guard.exe" --guard-update "my data""#
        );
        assert!(login_line(guard, "--guard-update", Path::new(&"d".repeat(230))).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn the_entry_for_the_next_login_is_written_and_removed() {
        let there = || reg(&["query", RUN_ONCE_KEY, "/v", RESUME]).is_ok();
        let command = (Path::new("cmd.exe"), "/c", Path::new("rem"));
        run_at_next_login(Some(command)).unwrap();
        assert!(there());
        run_at_next_login(None).unwrap();
        assert!(!there());
    }

    #[test]
    fn open_with_lists_lumen_without_taking_any_file_type_over() {
        let changes = windows_changes(Offer::UnderOpenWith, true, Path::new("lumen-desktop.exe"));
        assert!(changes.iter().all(|change| change[1].starts_with(OPEN_KEY)));
        let entry = linux_entry(Offer::UnderOpenWith, Path::new("/opt/lumen"));
        assert!(entry.contains("NoDisplay=true\nMimeType=text/markdown;"));
    }
}
