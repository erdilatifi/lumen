pub mod abstain;
pub mod config;
pub mod crash;
pub mod error;
pub mod events;
pub mod fold;
pub mod fusion;
pub mod injection;
pub mod lexical;
pub mod net;
pub mod pack;
pub mod paragraph;
pub mod provenance;
pub mod question;
pub mod remap;
pub mod span;
pub mod suspects;
pub mod temporal;
pub mod text;
pub mod traits;
pub mod types;

pub use error::{Error, Result};

pub const TROUBLESHOOTING: &str = "https://erdilatifi.github.io/lumen/troubleshooting.html";

pub fn content_hash(text: &str) -> String {
    bytes_hash(text.as_bytes())
}

pub fn bytes_hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(bytes))
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}
