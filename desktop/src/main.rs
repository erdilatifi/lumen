#![windows_subsystem = "windows"]

mod job;
mod server;

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use server::Server;
use tauri::{AppHandle, Manager, RunEvent, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const START_LIMIT: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(50);
const READY_FRAGMENT: &str = "lumen-ready";
const READY_SCRIPT: &str = r#"
const timer = setInterval(() => {
  if (document.querySelector('#root button, #root input, #root textarea, #root a')) {
    clearInterval(timer);
    history.replaceState(history.state, '', location.pathname + location.search + '#lumen-ready');
  }
}, 50);
"#;

fn main() {
    let started = Instant::now();
    let app = tauri::Builder::default()
        .setup(move |app| {
            let data_dir = data_dir(app.handle())?;
            let server = Server::start(&data_dir)?;
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Lumen")
                .inner_size(1200.0, 800.0)
                .data_directory(data_dir.join("webview"))
                .initialization_script(READY_SCRIPT)
                .disable_drag_drop_handler()
                .build()?;
            app.manage(Mutex::new(server));
            std::thread::spawn(move || open_web_app(&window, started));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the desktop window could not start");
    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Ok(mut server) = app.state::<Mutex<Server>>().lock()
        {
            server.stop();
        }
    });
}

fn data_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    match std::env::var_os("LUMEN_DATA_DIR") {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => Ok(app.path().app_local_data_dir()?.join("data")),
    }
}

fn open_web_app(window: &WebviewWindow, started: Instant) {
    let app = window.app_handle();
    let state = app.state::<Mutex<Server>>();
    let (port, pid) = match state.lock() {
        Ok(server) => (server.port, server.pid()),
        Err(_) => return app.exit(1),
    };
    let healthy = wait(started, || {
        let alive = state.lock().is_ok_and(|mut server| server.running());
        (!alive)
            .then_some(false)
            .or_else(|| server::healthy(port).then_some(true))
    });
    let url = Url::parse(&format!("http://127.0.0.1:{port}/"));
    let opened = healthy == Some(true) && url.is_ok_and(|url| window.navigate(url).is_ok());
    if !opened {
        return app.exit(1);
    }
    let ready = wait(started, || {
        let url = window.url().ok()?;
        (url.fragment() == Some(READY_FRAGMENT)).then_some(())
    });
    if ready.is_some() {
        report_ready(started.elapsed(), port, pid);
    }
}

fn wait<T>(started: Instant, mut check: impl FnMut() -> Option<T>) -> Option<T> {
    while started.elapsed() < START_LIMIT {
        if let Some(value) = check() {
            return Some(value);
        }
        std::thread::sleep(POLL);
    }
    None
}

fn report_ready(elapsed: Duration, port: u16, server_pid: u32) {
    let Some(file) = std::env::var_os("LUMEN_DESKTOP_READY_FILE").map(PathBuf::from) else {
        return;
    };
    let report = format!(
        r#"{{"ms":{},"port":{port},"server_pid":{server_pid}}}"#,
        elapsed.as_millis()
    );
    let draft = file.with_extension("tmp");
    if std::fs::write(&draft, report).is_ok() {
        let _ = std::fs::rename(draft, file);
    }
}
