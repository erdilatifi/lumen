use std::net::SocketAddr;
use std::process::Command;

use tauri::Url;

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

pub fn on_loopback(url: &Url) -> bool {
    url.scheme() == "http" && url.host_str() == Some("127.0.0.1")
}

pub fn parked(local: &Url, current: &Url) -> Option<Url> {
    if !on_loopback(current) {
        return None;
    }
    let back = match current.query() {
        Some(query) => format!("{}?{query}", current.path()),
        None => current.path().to_string(),
    };
    let mut page = local.clone();
    page.query_pairs_mut().append_pair("back", &back);
    Some(page)
}

pub fn web_app(server: SocketAddr, current: Option<&Url>) -> Option<Url> {
    let mut page = Url::parse(&origin(server)).ok()?;
    if let Some((_, back)) =
        current.and_then(|current| current.query_pairs().find(|(name, _)| name == "back"))
    {
        let (path, query) = match back.split_once('?') {
            Some((path, query)) => (path, Some(query)),
            None => (back.as_ref(), None),
        };
        page.set_path(path);
        page.set_query(query);
    }
    Some(page)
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

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn a_dead_server_is_left_and_the_screen_comes_back_on_the_new_one() {
        let local = url("http://tauri.localhost/index.html");
        let new = "127.0.0.1:7701".parse().unwrap();
        for (shown, back) in [
            ("http://127.0.0.1:7700/", "/"),
            (
                "http://127.0.0.1:7700/observatory?a=1&b=%202#part",
                "/observatory?a=1&b=%202",
            ),
        ] {
            let waiting = parked(&local, &url(shown)).unwrap();
            assert!(kept(waiting.as_str()) && !waiting.as_str().contains(":7700"));
            assert_eq!(
                web_app(new, Some(&waiting)).unwrap().as_str(),
                format!("http://127.0.0.1:7701{back}")
            );
        }
        assert_eq!(parked(&local, &local), None);
        for current in [None, Some(&local)] {
            assert_eq!(
                web_app(new, current).unwrap().as_str(),
                "http://127.0.0.1:7701/"
            );
        }
        let forged = url("http://tauri.localhost/index.html?back=%2F%2Fexample.com%2F");
        assert_eq!(
            web_app(new, Some(&forged)).unwrap().host_str(),
            Some("127.0.0.1")
        );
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
