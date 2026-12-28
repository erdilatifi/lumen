#![windows_subsystem = "windows"]

mod api;
#[path = "../../crates/lumen-core/src/crash.rs"]
mod crash;
mod desk;
mod handover;
mod instance;
mod logs;
mod notices;
mod pages;
mod picker;
mod preferences;
mod presence;
mod restarts;
mod server;
mod session;
mod supervisor;
mod system;
mod toast;
mod tray;
#[cfg(target_os = "linux")]
mod tray_host;
mod update;

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use desk::Desk;
use instance::{Claim, Instance, Start};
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
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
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
            let instance = only_instance(app.handle())?;
            let data_dir = data_dir(app.handle())?;
            crash::record_panics(&data_dir, "lumen-desktop");
            let logs = Logs::start(&data_dir)?;
            let loads = logs.clone();
            let noted = logs.clone();
            let session = Session::default();
            let shown = session.clone();
            let handed = session.clone();
            let dialogs = app.handle().clone();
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
            WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::default())
                .title("Lumen")
                .inner_size(1200.0, 800.0)
                .visible(!in_background)
                .disable_drag_drop_handler()
                .initialization_script(session::WAIT_FOR_SECRET)
                .initialization_script(picker::OFFER)
                .on_navigation(move |url| {
                    if picker::asks(url) {
                        picker::choose(&dialogs, WINDOW, shown.clone());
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
            let folders = Folders {
                program: program_dir()?,
                shipped: app.path().resource_dir()?,
                data: data_dir,
            };
            let supervisor =
                Supervisor::start(app.handle().clone(), folders.clone(), logs, session, desk);
            app.manage(supervisor);
            update::set_up(app.handle(), folders)?;
            match instance {
                Ok(instance) => {
                    let app = app.handle().clone();
                    instance.listen(move |start| started_again(&app, &start));
                }
                Err(error) => noted.note(&format!("another start is not noticed: {error}")),
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the desktop window could not start");
    app.run(|app, event| match event {
        RunEvent::Exit => {
            let instance = app.try_state::<Instance>();
            if let Some(instance) = &instance {
                instance.refuse();
            }
            if let Some(supervisor) = app.try_state::<Supervisor>() {
                supervisor.stop();
            }
            if let Some(instance) = &instance {
                instance.release();
            }
            if app.state::<OpensAgain>().0.load(Ordering::SeqCst) {
                app.cleanup_before_exit();
                let _ = tauri::process::current_binary(&app.env())
                    .and_then(|program| Command::new(program).spawn());
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => bring_forward(app),
        _ => {}
    });
}

fn only_instance(app: &AppHandle) -> tauri::Result<io::Result<Instance>> {
    let folder = app.path().app_local_data_dir()?;
    let code = match instance::claim(&folder, &Start::of_this_process(), instance::PATIENCE) {
        Ok(Claim::First(instance)) => {
            app.manage(instance.clone());
            return Ok(Ok(instance));
        }
        Err(error) => return Ok(Err(error)),
        Ok(Claim::HandedOver) => 0,
        Ok(Claim::Unanswered) => {
            eprintln!("Lumen is already running but does not answer.");
            1
        }
    };
    app.cleanup_before_exit();
    std::process::exit(code)
}

fn started_again(app: &AppHandle, start: &Start) {
    if !start.arguments.iter().any(|a| a == IN_BACKGROUND) {
        bring_forward(app);
    }
    if let Some(desk) = app.try_state::<Desk>() {
        desk.open(desk::files(&start.arguments, Path::new(&start.folder)));
    }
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
