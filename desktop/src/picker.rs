use tauri::{AppHandle, Manager, Url};
use tauri_plugin_dialog::DialogExt;

use crate::session::Session;

pub const OFFER: &str = "window.lumenChooseFolder = () => new Promise((give) => { window.lumenGiveFolder = give; location.href = \"lumen-desktop://folder\"; });";

pub fn asks(url: &Url) -> bool {
    url.scheme() == "lumen-desktop" && url.host_str() == Some("folder")
}

pub fn choose(app: &AppHandle, window: &str, session: Session) {
    let Some(window) = app.get_webview_window(window) else {
        return;
    };
    if !session.shows_server_page() {
        return;
    }
    app.dialog()
        .file()
        .set_parent(&window)
        .pick_folder(move |folder| {
            let folder = folder.and_then(|folder| folder.into_path().ok());
            let script = window
                .url()
                .ok()
                .and_then(|url| session.give_folder(url.as_str(), folder.as_deref()));
            if let Some(script) = script {
                let _ = window.eval(script);
            }
        });
}
