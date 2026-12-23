use std::process::Command;

const OWN_HOSTS: [&str; 2] = ["127.0.0.1", "tauri.localhost"];

pub fn belongs_to_lumen(url: &str) -> bool {
    let url = url.strip_prefix("blob:").unwrap_or(url);
    url == "about:blank"
        || url.starts_with("tauri://localhost/")
        || web_host(url).is_some_and(|host| OWN_HOSTS.contains(&host))
}

pub fn open_in_browser(url: &str) {
    if web_host(url).is_none() {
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

fn web_host(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    host.split(':').next()
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert!(belongs_to_lumen(url), "{url}");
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
        ] {
            assert!(!belongs_to_lumen(url), "{url}");
        }
    }
}
