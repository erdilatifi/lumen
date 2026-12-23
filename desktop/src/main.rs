#![windows_subsystem = "windows"]

#[path = "../../crates/lumen-core/src/crash.rs"]
mod crash;
mod logs;
mod pages;
mod restarts;
mod server;
mod session;
mod supervisor;
mod update;

use std::io;
use std::path::PathBuf;

use logs::Logs;
use server::Folders;
use session::Session;
use supervisor::Supervisor;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

const WINDOW: &str = "main";

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            bring_forward(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = data_dir(app.handle())?;
            crash::record_panics(&data_dir, "lumen-desktop");
            let logs = Logs::start(&data_dir)?;
            let loads = logs.clone();
            let session = Session::default();
            let shown = session.clone();
            let handed = session.clone();
            WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::default())
                .title("Lumen")
                .inner_size(1200.0, 800.0)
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
                        if let Some(script) = handed.hand_over(page.url().as_str())
                            && window.eval(script).is_err()
                        {
                            loads.note("the page did not get the start secret");
                        }
                        loads.note(&format!("page {}", page.url()));
                    }
                })
                .build()?;
            let folders = Folders {
                program: program_dir()?,
                shipped: app.path().resource_dir()?,
                data: data_dir,
            };
            let supervisor =
                Supervisor::start(app.handle().clone(), folders.clone(), logs, session);
            app.manage(supervisor);
            update::set_up(app.handle(), folders)?;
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
