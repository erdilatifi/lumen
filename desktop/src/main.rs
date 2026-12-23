#![windows_subsystem = "windows"]

mod api;
mod desk;
mod logs;
mod notices;
mod pages;
mod preferences;
mod restarts;
mod server;
mod session;
mod supervisor;
mod system;
mod tray;

use std::io;
use std::path::{Path, PathBuf};

use desk::Desk;
use logs::Logs;
use session::Session;
use supervisor::Supervisor;
use system::IN_BACKGROUND;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const WINDOW: &str = "main";

fn main() {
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
        .plugin(tauri_plugin_notification::init())
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && let Some(desk) = window.try_state::<Desk>()
                && desk.stays()
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(|app| {
            let data_dir = data_dir(app.handle())?;
            let logs = Logs::start(&data_dir)?;
            let loads = logs.clone();
            let session = Session::default();
            let shown = session.clone();
            let handed = session.clone();
            let desk = Desk::new(app.handle().clone(), &data_dir, logs.clone());
            app.manage(desk.clone());
            let arguments: Vec<String> = std::env::args_os()
                .filter_map(|argument| argument.into_string().ok())
                .collect();
            let tray = tray::add(app.handle(), &desk);
            if let Err(error) = &tray {
                logs.note(&format!("no tray icon: {error}"));
            }
            let hidden = tray.is_ok() && arguments.iter().any(|a| a == IN_BACKGROUND);
            WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::default())
                .title("Lumen")
                .inner_size(1200.0, 800.0)
                .visible(!hidden)
                .disable_drag_drop_handler()
                .initialization_script(session::WAIT_FOR_SECRET)
                .on_navigation(move |url| {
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
                    if page.event() == PageLoadEvent::Started {
                        handed.loading(page.url());
                    } else {
                        handed.loaded(page.url());
                        let seen = loads.clone();
                        loads.note(&format!("DBG hand_over={}", handed.hand_over(page.url().as_str()).is_some()));
                        let r = window.eval_with_callback("[location.origin, typeof window.lumenGiveStartSecret, document.readyState]", move |answer| seen.note(&format!("DBG answer {answer}")));
                        loads.note(&format!("DBG eval {r:?}"));
                        if let Some(script) = handed.hand_over(page.url().as_str())
                            && window.eval(script).is_err()
                        {
                            loads.note("the page did not get the start secret");
                        }
                        loads.note(&format!("page {}", page.url()));
                    }
                })
                .build()?;
            desk.open(desk::files(&arguments, &std::env::current_dir()?));
            desk.clone().watch(session.clone());
            let supervisor = Supervisor::start(
                app.handle().clone(),
                program_dir()?,
                data_dir,
                logs,
                session,
                desk,
            );
            app.manage(supervisor);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the desktop window could not start");
    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Some(supervisor) = app.try_state::<Supervisor>()
        {
            supervisor.stop();
        }
    });
}

fn bring_forward(app: &AppHandle) {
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
