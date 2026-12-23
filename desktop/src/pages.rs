use std::net::SocketAddr;
use std::process::Command;

const LOCAL_ROOTS: [&str; 2] = ["tauri://localhost/", "http://tauri.localhost/"];

pub fn origin(server: SocketAddr) -> String {
    format!("http://{server}")
}

pub fn on_server(url: &str, server: SocketAddr) -> bool {
    url.strip_prefix(&origin(server))
        .is_some_and(|rest| rest.starts_with('/'))
}

pub fn belongs_to_lumen(url: &str, server: Option<SocketAddr>) -> bool {
    let url = url.strip_prefix("blob:").unwrap_or(url);
    url == "about:blank"
        || LOCAL_ROOTS.iter().any(|root| url.starts_with(root))
        || server.is_some_and(|server| on_server(url, server))
}

pub fn open_in_browser(url: &str) {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return;
    }
    let (program, arguments): (&str, &[&str]) = if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    if let Ok(mut opener) = Command::new(program).args(arguments).arg(url).spawn() {
        std::thread::spawn(move || opener.wait());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(url: &str) -> bool {
        belongs_to_lumen(url, Some("127.0.0.1:7700".parse().unwrap()))
    }

    #[test]
    fn the_server_and_the_local_screen_stay_in_the_window() {
        for url in [
            "http://127.0.0.1:7700/",
            "http://127.0.0.1:7700/lab?x=1#y",
            "blob:http://127.0.0.1:7700/0a1b",
            "http://tauri.localhost/index.html?log=a",
            "tauri://localhost/index.html",
            "about:blank",
        ] {
            assert!(kept(url), "{url}");
        }
    }

    #[test]
    fn every_other_page_is_kept_out_of_the_window() {
        for url in [
            "https://example.com/",
            "http://127.0.0.1.example.com/",
            "http://127.0.0.1:80@example.com/",
            "https://example.com/?next=http://127.0.0.1/",
            "file:///C:/secret.txt",
            "data:text/html,x",
            "http://127.0.0.1:7701/",
            "http://127.0.0.1:77000/",
            "http://127.0.0.1/",
            "https://127.0.0.1:7700/",
            "http://localhost:7700/",
            "http://127.0.0.1:7700@example.com/",
            "blob:http://127.0.0.1:7701/0a1b",
        ] {
            assert!(!kept(url), "{url}");
        }
    }
}
