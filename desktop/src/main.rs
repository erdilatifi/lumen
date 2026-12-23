#![windows_subsystem = "windows"]

mod logs;
mod restarts;
mod server;
mod supervisor;

use std::io;
use std::path::PathBuf;

use logs::Logs;
use supervisor::Supervisor;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

const WINDOW: &str = "main";

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            bring_forward(app);
        }))
        .setup(|app| {
            let data_dir = data_dir(app.handle())?;
            let logs = Logs::start(&data_dir)?;
            let pages = logs.clone();
            WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::default())
                .title("Lumen")
                .inner_size(1200.0, 800.0)
                .disable_drag_drop_handler()
                .on_page_load(move |_, page| {
                    if page.event() == PageLoadEvent::Finished {
                        pages.note(&format!("page {}", page.url()));
                    }
                })
                .build()?;
            let supervisor =
                Supervisor::start(app.handle().clone(), program_dir()?, data_dir, logs);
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
