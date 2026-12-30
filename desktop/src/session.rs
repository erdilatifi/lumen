use std::collections::HashSet;
use std::io;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Url;

use crate::api::Api;
use crate::pages;

pub const WAIT_FOR_SECRET: &str =
    "window.lumenStartSecret = new Promise((give) => { window.lumenGiveStartSecret = give; });";

#[derive(Clone, Serialize, Deserialize)]
pub struct Secret(String);

impl Secret {
    pub const LINE: usize = 65;

    pub fn new() -> io::Result<Self> {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
        Ok(Self(
            bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        ))
    }

    pub fn write_line(&self, mut input: impl io::Write) -> io::Result<()> {
        writeln!(input, "{}", self.0)?;
        input.flush()
    }

    pub fn is_line(&self, given: &[u8]) -> bool {
        Sha256::digest(given) == Sha256::digest(format!("{}\n", self.0))
    }
}

#[derive(Clone, Default)]
pub struct Session {
    server: Arc<Mutex<Option<(SocketAddr, Secret)>>>,
    served: Arc<Mutex<HashSet<SocketAddr>>>,
    on_server_page: Arc<AtomicBool>,
    page: Arc<AtomicU64>,
    without_secret: Arc<AtomicU64>,
}

impl Session {
    pub fn loading(&self, url: &Url) {
        if pages::on_loopback(url) {
            self.on_server_page.store(true, Ordering::SeqCst);
        }
    }

    pub fn loaded(&self, url: &Url) {
        self.on_server_page
            .store(pages::on_loopback(url), Ordering::SeqCst);
    }

    pub fn shows_server_page(&self) -> bool {
        self.on_server_page.load(Ordering::SeqCst)
    }

    pub fn expect_secret(&self, url: &Url) -> Option<u64> {
        let page = self.page.fetch_add(1, Ordering::SeqCst) + 1;
        let waits = pages::on_loopback(url);
        self.without_secret
            .store(if waits { page } else { 0 }, Ordering::SeqCst);
        waits.then_some(page)
    }

    pub fn page_works(&self) -> bool {
        self.shows_server_page()
            && self.page.load(Ordering::SeqCst) > 0
            && self.without_secret.load(Ordering::SeqCst) == 0
    }

    pub fn awaits_secret(&self, page: u64) -> bool {
        self.without_secret.load(Ordering::SeqCst) == page
    }

    pub fn secret_taken(&self, page: u64) {
        let _ = self
            .without_secret
            .compare_exchange(page, 0, Ordering::SeqCst, Ordering::SeqCst);
    }

    pub fn open(&self, address: SocketAddr, secret: Secret) {
        self.served().insert(address);
        *self.current() = Some((address, secret));
    }

    pub fn close(&self) {
        *self.current() = None;
    }

    pub fn api(&self) -> Option<Api> {
        let current = self.current();
        let (address, secret) = current.as_ref()?;
        Some(Api::new(*address, secret.0.clone()))
    }

    pub fn holds(&self, url: &str) -> bool {
        let address = self.current().as_ref().map(|(address, _)| *address);
        pages::belongs_to_lumen(url, address)
    }

    pub fn leads_outside(&self, url: &str) -> bool {
        !self.holds(url)
            && !self
                .served()
                .iter()
                .any(|address| pages::belongs_to_lumen(url, Some(*address)))
    }

    pub fn hand_over(&self, url: &str) -> Option<String> {
        let current = self.current();
        let (address, secret) = current.as_ref()?;
        pages::on_server(url, *address).then(|| {
            format!(
                "location.origin === \"{}\" && !!window.lumenGiveStartSecret && \
                 (window.lumenGiveStartSecret(\"{}\"), true)",
                pages::origin(*address),
                secret.0
            )
        })
    }

    pub fn give_folder(&self, url: &str, folder: Option<&Path>) -> Option<String> {
        let current = self.current();
        let (address, _) = current.as_ref()?;
        let folder = serde_json::json!(folder.map(Path::to_string_lossy));
        pages::on_server(url, *address).then(|| {
            format!(
                "location.origin === \"{}\" && window.lumenGiveFolder?.({folder})",
                pages::origin(*address)
            )
        })
    }

    fn current(&self) -> MutexGuard<'_, Option<(SocketAddr, Secret)>> {
        self.server.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn served(&self) -> MutexGuard<'_, HashSet<SocketAddr>> {
        self.served.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(secret: &Secret) -> String {
        let mut written = Vec::new();
        secret.write_line(&mut written).unwrap();
        String::from_utf8(written).unwrap()
    }

    #[test]
    fn each_start_gets_its_own_secret_written_as_one_line() {
        let first = line(&Secret::new().unwrap());
        let value = first.strip_suffix('\n').unwrap();
        assert_eq!(value.len(), 64);
        assert!(value.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(first, line(&Secret::new().unwrap()));
    }

    #[test]
    fn the_secret_goes_only_to_a_page_of_the_running_server() {
        let session = Session::default();
        let secret = Secret::new().unwrap();
        let own = "http://127.0.0.1:7700/";
        assert_eq!(session.hand_over(own), None);

        session.open("127.0.0.1:7700".parse().unwrap(), secret.clone());
        let script = session.hand_over(own).unwrap();
        assert!(script.starts_with("location.origin === \"http://127.0.0.1:7700\" && "));
        assert!(script.contains(line(&secret).trim_end()));
        for url in [
            "http://127.0.0.1:7701/",
            "http://127.0.0.1:77000/",
            "http://127.0.0.1:7700@example.com/",
            "http://localhost:7700/",
            "tauri://localhost/index.html",
            "about:blank",
        ] {
            assert_eq!(session.hand_over(url), None, "{url}");
        }

        session.close();
        assert_eq!(session.hand_over(own), None);
        assert!(!session.holds(own));
    }

    #[test]
    fn a_page_of_a_stopped_server_is_never_opened_in_the_browser() {
        let session = Session::default();
        session.open("127.0.0.1:7700".parse().unwrap(), Secret::new().unwrap());
        session.close();
        let stopped = "http://127.0.0.1:7700/projects?id=1";
        assert!(!session.holds(stopped) && !session.leads_outside(stopped));

        session.open("127.0.0.1:7701".parse().unwrap(), Secret::new().unwrap());
        assert!(!session.holds(stopped) && !session.leads_outside(stopped));
        assert!(!session.leads_outside("http://127.0.0.1:7701/"));
        for url in ["https://example.com/", "http://127.0.0.1:7702/"] {
            assert!(session.leads_outside(url), "{url}");
        }
    }

    #[test]
    fn a_chosen_folder_is_given_to_the_page_of_this_server_only() {
        let session = Session::default();
        session.open("127.0.0.1:7700".parse().unwrap(), Secret::new().unwrap());
        let folder = Path::new("C:\\Notes \"old\"");
        let script = session.give_folder("http://127.0.0.1:7700/knowledge", Some(folder));
        assert_eq!(
            script.unwrap(),
            "location.origin === \"http://127.0.0.1:7700\" && \
             window.lumenGiveFolder?.(\"C:\\\\Notes \\\"old\\\"\")"
        );
        let cancelled = session.give_folder("http://127.0.0.1:7700/", None).unwrap();
        assert!(cancelled.ends_with("window.lumenGiveFolder?.(null)"));
        assert_eq!(
            session.give_folder("http://127.0.0.1:7701/", Some(folder)),
            None
        );
        assert_eq!(
            session.give_folder("https://example.com/", Some(folder)),
            None
        );
    }
}
