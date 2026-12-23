use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use tauri::menu::{Menu, MenuItem, Submenu};
use tauri::{AppHandle, Manager, Runtime, Url};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogResult};

use crate::guard;
use crate::rollback::{Kind, Rollback, State, window_name};
use crate::server::{self, Folders};
use crate::supervisor::{LOCAL_PAGE, Supervisor};
use crate::system::IN_BACKGROUND;

const CHECK: &str = "update-check";
const FROM_FILE: &str = "update-file";
const INSTALL: &str = "Install";
const SKIP: &str = "Skip this version";
const LATER: &str = "Remind me later";
const SENDS: &str = "A check sends the version, the system and the channel, and nothing about you.";
const BUILT_IN: bool = matches!(option_env!("LUMEN_UPDATE_KEY"), Some(key) if !key.is_empty());

static BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Report {
    Off,
    Current {
        version: String,
    },
    Available {
        version: String,
        notes: String,
        security: bool,
        postponed: bool,
    },
    Ready {
        version: String,
        path: PathBuf,
        sha256: String,
    },
}

pub struct Busy;

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

pub fn begin() -> Option<Busy> {
    (!BUSY.swap(true, Ordering::SeqCst)).then_some(Busy)
}

enum Asked {
    AtStart,
    FromMenu,
    FromFile,
}

pub fn set_up(app: &AppHandle, folders: Folders, look_now: bool) -> tauri::Result<()> {
    if !BUILT_IN {
        return Ok(());
    }
    add_menu(app)?;
    let menu_folders = folders.clone();
    app.on_menu_event(move |app, event| {
        if event.id() == CHECK {
            start(app, &menu_folders, Asked::FromMenu);
        } else if event.id() == FROM_FILE {
            start(app, &menu_folders, Asked::FromFile);
        }
    });
    if look_now {
        start(app, &folders, Asked::AtStart);
    }
    Ok(())
}

fn add_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let check = MenuItem::with_id(app, CHECK, "Check for updates", true, None::<&str>)?;
    let file = MenuItem::with_id(
        app,
        FROM_FILE,
        "Install an update from a file…",
        true,
        None::<&str>,
    )?;
    let updates = Submenu::with_items(app, "Updates", true, &[&check, &file])?;
    let menu = if cfg!(target_os = "macos") {
        Menu::default(app)?
    } else {
        Menu::new(app)?
    };
    menu.append(&updates)?;
    app.set_menu(menu)?;
    Ok(())
}

fn start(app: &AppHandle, folders: &Folders, asked: Asked) {
    let Some(busy) = begin() else {
        return;
    };
    let (app, folders) = (app.clone(), folders.clone());
    std::thread::spawn(move || {
        let _busy = busy;
        let done = offer(&app, &folders, &asked);
        if let Err(error) = done
            && !matches!(asked, Asked::AtStart)
        {
            tell(&app, &format!("{error}\n\nThis version keeps working."));
        }
    });
}

fn offer(app: &AppHandle, folders: &Folders, asked: &Asked) -> Result<(), String> {
    let mut download = vec!["--download", "--kind", kind()];
    let file;
    if let Asked::FromFile = asked {
        let picked = app
            .dialog()
            .file()
            .add_filter("latest.json", &["json"])
            .blocking_pick_file();
        let Some(picked) = picked else {
            return Ok(());
        };
        file = picked
            .into_path()
            .map_err(|error| error.to_string())?
            .display()
            .to_string();
        download.extend(["--file", &file]);
    } else {
        match ask(folders, &["--check"])? {
            Report::Available {
                version,
                notes,
                security,
                postponed,
            } => {
                if postponed && matches!(asked, Asked::AtStart) {
                    return Ok(());
                }
                match offered(app, &version, &notes, security) {
                    MessageDialogResult::Custom(choice) if choice == INSTALL => {}
                    MessageDialogResult::Custom(choice) if choice == SKIP => {
                        return skip(folders, &version);
                    }
                    _ => return later(folders),
                }
            }
            Report::Current { version } => {
                if matches!(asked, Asked::FromMenu) {
                    tell(app, &format!("Lumen {version} is the newest version."));
                }
                return Ok(());
            }
            Report::Off | Report::Ready { .. } => return Ok(()),
        }
    }
    match ask(folders, &download)? {
        Report::Ready {
            version,
            path,
            sha256,
        } => install(app, folders, &version, &path, &sha256),
        Report::Current { version } => {
            tell(
                app,
                &format!("This file is not newer than Lumen {version}."),
            );
            Ok(())
        }
        Report::Off | Report::Available { .. } => Ok(()),
    }
}

fn offered(app: &AppHandle, version: &str, notes: &str, security: bool) -> MessageDialogResult {
    let fix = if security {
        " It fixes a security problem."
    } else {
        ""
    };
    app.dialog()
        .message(format!(
            "Lumen {version} is available.{fix}\n\n{notes}\n\n{SENDS}"
        ))
        .title("Lumen")
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            INSTALL.into(),
            SKIP.into(),
            LATER.into(),
        ))
        .blocking_show_with_result()
}

pub fn skip(folders: &Folders, version: &str) -> Result<(), String> {
    run(folders, &["--skip", version]).map(drop)
}

pub fn later(folders: &Folders) -> Result<(), String> {
    run(folders, &["--later"]).map(drop)
}

pub fn show(app: &AppHandle, what: &str) {
    let Ok(mut page) = Url::parse(LOCAL_PAGE) else {
        return;
    };
    page.query_pairs_mut().append_pair("busy", what);
    if let Some(window) = app.get_webview_window(crate::WINDOW) {
        let _ = window.navigate(page);
    }
}

pub fn tell(app: &AppHandle, message: &str) {
    app.dialog().message(message).title("Lumen").blocking_show();
}

fn confirmed(app: &AppHandle, message: &str) -> bool {
    app.dialog()
        .message(message)
        .title("Lumen")
        .buttons(MessageDialogButtons::OkCancelCustom(
            INSTALL.into(),
            "Not now".into(),
        ))
        .blocking_show()
}

fn install(
    app: &AppHandle,
    folders: &Folders,
    version: &str,
    package: &Path,
    sha256: &str,
) -> Result<(), String> {
    let Some((kind, program)) = own_program()? else {
        tell(
            app,
            &format!(
                "Lumen {version} is checked and ready. Close Lumen and install this file:\n\n{}",
                package.display()
            ),
        );
        return Ok(());
    };
    if !confirmed(app, &question(version)) {
        return Ok(());
    }
    let current = app.package_info().version.to_string();
    let state = State {
        package: package.to_path_buf(),
        sha256: sha256.to_string(),
        background: std::env::args().any(|argument| argument == IN_BACKGROUND),
        ..State::new(&current, version, kind, &program)
    };
    app.state::<Supervisor>().stop();
    show(app, "updating");
    match hand_over(folders, state) {
        Ok(()) => app.exit(0),
        Err(error) => {
            tell(
                app,
                &format!("The update was not installed: {error}\n\nThis version keeps working."),
            );
            app.restart();
        }
    }
    Ok(())
}

fn question(version: &str) -> String {
    format!(
        "Lumen will close, save a copy of your data and of this version, install {version} and \
         open again. If {version} does not start, this version and your data come back by \
         themselves."
    )
}

fn hand_over(folders: &Folders, state: State) -> io::Result<()> {
    let back = Rollback::new(&folders.data)?;
    if back.data_in_use() {
        return Err(io::Error::other("another Lumen uses the same data"));
    }
    back.save(state).inspect_err(|_| back.tidy())?;
    guard::spawn(&back).inspect_err(|_| {
        let _ = back.forget();
    })
}

fn own_program() -> Result<Option<(Kind, PathBuf)>, String> {
    if cfg!(windows) {
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        if program.file_name() != Some(window_name().as_ref()) {
            return Err("the program was renamed, so it cannot be updated".to_string());
        }
        return Ok(program
            .parent()
            .map(|folder| (Kind::Nsis, folder.to_path_buf())));
    }
    Ok(appimage().map(|file| (Kind::Appimage, file)))
}

fn kind() -> &'static str {
    if cfg!(windows) {
        "nsis"
    } else if appimage().is_some() {
        "appimage"
    } else {
        "deb"
    }
}

fn appimage() -> Option<PathBuf> {
    own_appimage(
        std::env::var_os("APPIMAGE")?.into(),
        Path::new(&std::env::var_os("APPDIR")?),
        &std::env::current_exe().ok()?,
    )
}

fn own_appimage(file: PathBuf, mounted: &Path, program: &Path) -> Option<PathBuf> {
    program
        .starts_with(mounted.canonicalize().ok()?)
        .then_some(file)
}

pub fn hold(package: &Path, sha256: &str) -> io::Result<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 1);
    let mut file = options.open(package)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    if hex::encode(hash.finalize()).eq_ignore_ascii_case(sha256) {
        Ok(file)
    } else {
        Err(io::Error::other(
            "the downloaded file was changed after it was checked; nothing was installed",
        ))
    }
}

pub fn replace(new: &Path, old: &Path, sha256: &str) -> io::Result<()> {
    let mut staged = old.as_os_str().to_os_string();
    staged.push(".new");
    let staged = PathBuf::from(staged);
    let done = std::fs::copy(new, &staged)
        .and_then(|_| make_runnable(&staged))
        .and_then(|()| File::options().write(true).open(&staged)?.sync_all())
        .and_then(|()| hold(&staged, sha256).map(drop))
        .and_then(|()| std::fs::rename(&staged, old));
    if done.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    done
}

#[cfg(unix)]
fn make_runnable(program: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_runnable(_: &Path) -> io::Result<()> {
    Ok(())
}

fn ask(folders: &Folders, arguments: &[&str]) -> Result<Report, String> {
    let printed = run(folders, arguments)?;
    serde_json::from_str(printed.trim()).map_err(|error| error.to_string())
}

fn run(folders: &Folders, arguments: &[&str]) -> Result<String, String> {
    let output = server::lumen(folders)
        .and_then(|mut command| command.args(["update", "--json"]).args(arguments).output())
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(reason(&String::from_utf8_lossy(&output.stderr)))
    }
}

pub fn reason(log: &str) -> String {
    let error = log.rsplit_once("Error: ").map_or(log, |(_, error)| error);
    error
        .split("\n\nCaused by:")
        .next()
        .unwrap_or(error)
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("lumen-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn the_program_is_replaced_only_by_a_complete_copy() {
        let folder = scratch("replace");
        let signed = hex::encode(Sha256::digest("new"));
        let (old, new) = (folder.join("Lumen.AppImage"), folder.join("download"));
        std::fs::write(&old, "old").unwrap();
        assert!(replace(&new, &old, &signed).is_err());
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "old");

        std::fs::write(&new, "swapped").unwrap();
        assert!(replace(&new, &old, &signed).is_err());
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "old");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);

        std::fs::write(&new, "new").unwrap();
        replace(&new, &old, &signed).unwrap();
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "new");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_installer_changed_after_its_check_does_not_run() {
        let folder = scratch("hold");
        let installer = folder.join("setup.exe");
        std::fs::write(&installer, "new").unwrap();
        let signed = hex::encode(Sha256::digest("new"));
        let held = hold(&installer, &signed).unwrap();
        assert_eq!(
            std::fs::write(&installer, "swapped").is_err(),
            cfg!(windows)
        );
        drop(held);
        std::fs::write(&installer, "swapped").unwrap();
        assert!(hold(&installer, &signed).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_appimage_of_another_program_is_not_replaced() {
        let folder = scratch("appimage").canonicalize().unwrap();
        let (mounted, file) = (folder.join("mounted"), folder.join("Other.AppImage"));
        std::fs::create_dir_all(&mounted).unwrap();
        let own = |program: PathBuf| own_appimage(file.clone(), &mounted, &program);
        assert_eq!(
            own(mounted.join("usr/bin/lumen-desktop")),
            Some(file.clone())
        );
        assert_eq!(own(folder.join("lumen-desktop")), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_answer_of_the_update_command_is_understood() {
        let printed = r#"{"state":"available","version":"9.0.0","notes":"n","security":true,"postponed":false}"#;
        assert_eq!(
            serde_json::from_str::<Report>(printed).unwrap(),
            Report::Available {
                version: "9.0.0".into(),
                notes: "n".into(),
                security: true,
                postponed: false,
            }
        );
        assert_eq!(
            serde_json::from_str::<Report>(
                r#"{"state":"ready","version":"9.0.0","path":"p","sha256":"h"}"#
            )
            .unwrap(),
            Report::Ready {
                version: "9.0.0".into(),
                path: "p".into(),
                sha256: "h".into(),
            }
        );
        assert_eq!(
            reason("WARN x\nError: the update server could not be reached\n\nCaused by:\n    dns"),
            "the update server could not be reached"
        );
    }
}
