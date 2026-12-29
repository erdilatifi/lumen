use lumen_core::injection::strip_invisible;
use thiserror::Error;

use crate::challenge::Challenge;

const SHOWN_CHARS: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Fault {
    #[error("nothing was sent: {0}")]
    NotSent(String),
    #[error("the server asks for a sign-in")]
    SignInNeeded(Challenge),
    #[error("the sign-in server no longer knows this client, so Lumen must register again")]
    ClientUnknown,
    #[error("the server refused: {0}")]
    Refused(String),
    #[error("it is not known what the server did: {0}")]
    Unknown(String),
}

pub(crate) fn shown(text: &str) -> String {
    strip_invisible(text)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(SHOWN_CHARS)
        .collect()
}
