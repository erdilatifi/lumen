#![windows_subsystem = "windows"]

mod api;
#[path = "../../crates/lumen-core/src/crash.rs"]
mod crash;
mod desk;
mod earlier;
mod guard;
mod handover;
mod logs;
mod notices;
mod pages;
mod preferences;
mod presence;
mod restarts;
mod rollback;
mod server;
mod session;
mod supervisor;
mod system;
mod tray;
#[cfg(target_os = "linux")]
mod tray_host;
mod update;

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use desk::Desk;
use guard::{Start, Trial};
use logs::Logs;
use server::Folders;
use session::Session;
use supervisor::Supervisor;
use system::IN_BACKGROUND;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const WINDOW: &str = "main";

#[derive(Default)]
struct OpensAgain(AtomicBool);

fn main() {
    let mut given = std::env::args_os().skip(1);
    if given.next().is_some_and(|first| first == guard::ARGUMENT) {
        let ended = given.next().map(|data| guard::run(Path::new(&data)));
        std::process::exit(i32::from(!matches!(ended, Some(Ok(())))));
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(
            |app, arguments, folder| {
                if !arguments.iter().any(|argument| argument == IN_BACKGROUND) {
                    bring_forward(app);
                }
                if let Some(desk) = app.try_state::<Desk>() {
                    desk.open(desk::files(&arguments, Path::new(&folder)));
                }
            },
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(OpensAgain::default())
        .on_window_event(|window, event| {
            let Some(desk) = window.try_state::<Desk>() else {
                return;
            };
            match event {
                WindowEvent::CloseRequested { api, .. } if desk.stays() => {
                    api.prevent_close();
                    desk.put_away();
                }
                WindowEvent::Focused(focused) => desk.focused(*focused),
                _ => {}
            }
        })
        .setup(|app| {
            let data_dir = data_dir(app.handle())?;
            crash::record_panics(&data_dir, "lumen-desktop");
            std::fs::create_dir_all(&data_dir)?;
            app.manage(guard::hold_window(&data_dir));
            let first_start = std::env::args_os().any(|argument| argument == guard::FIRST_START);
            let (returned, trial) = match guard::at_start(&data_dir, first_start, guard::spawn) {
                Start::Normal(returned) => (returned, None),
                Start::Trial(trial) => (None, Some(trial)),
                Start::Leave => {
                    app.handle().cleanup_before_exit();
                    std::process::exit(0);
                }
                Start::Stuck(problem) => {
                    earlier::stuck(app.handle(), data_dir, &problem);
                    return Ok(());
                }
            };
            let logs = Logs::start(&data_dir)?;
            let loads = logs.clone();
            let session = Session::default();
            let shown = session.clone();
            let handed = session.clone();
            let (desk, woken) = Desk::new(app.handle().clone(), &data_dir, logs.clone());
            app.manage(desk.clone());
            let arguments: Vec<String> = std::env::args_os()
                .filter_map(|argument| argument.into_string().ok())
                .collect();
            let tray = tray::add(app.handle(), &desk);
            if let Err(error) = &tray {
                logs.note(&format!("no tray icon: {error}"));
            }
            desk.tray_seen(tray.is_ok() && tray::is_seen(&desk));
            let in_background = arguments.iter().any(|a| a == IN_BACKGROUND);
            let folders = Folders {
                program: program_dir()?,
                shipped: app.path().resource_dir()?,
                data: data_dir.clone(),
            };
            let (asking, asked_for) = (app.handle().clone(), folders.clone());
            let known = [
                Some(session::WAIT_FOR_SECRET.to_string()),
                earlier::script(&data_dir),
            ];
            WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::default())
                .title("Lumen")
                .inner_size(1200.0, 800.0)
                .visible(!in_background)
                .disable_drag_drop_handler()
                .initialization_script(known.into_iter().flatten().collect::<Vec<_>>().join("\n"))
                .on_navigation(move |url| {
                    if url.as_str() == earlier::GO_BACK {
                        earlier::ask(&asking, &asked_for);
                        return false;
                    }
                    let own = shown.holds(url.as_str());
                    if !own {
                        pages::open_in_browser(url.as_str());
                    }
                    own
                })
                .on_new_window(|url, _| {
                    pages::open_in_browser(url.as_str());
                    NewWindowResponse::Deny
                })
                .on_download(|_, _| true)
                .on_page_load(move |window, page| {
                    let loaded = page.event() == PageLoadEvent::Finished;
                    if loaded {
                        handed.loaded(page.url());
                        loads.note(&format!("page {}", page.url()));
                    } else {
                        handed.loading(page.url());
                    }
                    handover::start(
                        window,
                        handed.clone(),
                        loads.clone(),
                        page.url().clone(),
                        loaded,
                    );
                })
                .build()?;
            if in_background {
                desk.put_away();
            }
            desk.open(desk::files(&arguments, &std::env::current_dir()?));
            desk.clone().watch(session.clone(), woken);
            let supervisor = Supervisor::start(
                app.handle().clone(),
                folders.clone(),
                logs.clone(),
                session.clone(),
                desk,
                trial.clone(),
            );
            app.manage(supervisor);
            if let Some(trial) = trial {
                app.manage(trial.clone());
                earlier::follow(app.handle(), trial, session, logs);
            }
            if let Some(state) = &returned {
                earlier::tell(app.handle(), &folders, state);
            }
            update::set_up(app.handle(), folders, returned.is_none())?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the desktop window could not start");
    app.run(|app, event| match event {
        RunEvent::Exit => {
            if let Some(trial) = app.try_state::<Trial>() {
                trial.paused();
            }
            if let Some(supervisor) = app.try_state::<Supervisor>() {
                supervisor.stop();
            }
            if app.state::<OpensAgain>().0.load(Ordering::SeqCst) {
                app.cleanup_before_exit();
                let _ = system::program().and_then(|program| Command::new(program).spawn());
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => bring_forward(app),
        _ => {}
    });
}

fn open_again(app: &AppHandle) {
    app.state::<OpensAgain>().0.store(true, Ordering::SeqCst);
    app.exit(0);
}

fn bring_forward(app: &AppHandle) {
    if let Some(desk) = app.try_state::<Desk>() {
        desk.came_back();
    }
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn data_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    match std::env::var_os("LUMEN_DATA_DIR") {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => Ok(app.path().app_local_data_dir()?.join("data")),
    }
}

fn program_dir() -> io::Result<PathBuf> {
    std::env::current_exe()?
        .parent()
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("the program has no folder"))
}
