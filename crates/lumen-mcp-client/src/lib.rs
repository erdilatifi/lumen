mod challenge;
mod connection;
mod events;
mod fault;
mod local;
mod protocol;
mod signin;
mod tool;
mod web;

use std::time::Duration;

pub use challenge::Challenge;
pub use connection::{Answer, Connection, Route};
pub use fault::Fault;
pub use local::Program;
pub use signin::{Client, Grant, SignIn, SignInServer};
pub use tool::{Approval, ApprovedTool, Definition, Dropped, Listing, ServerName, Standing};
pub use web::{Address, Reach};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub probe: Duration,
    pub start: Duration,
    pub list: Duration,
    pub call: Duration,
    pub message_bytes: usize,
    pub answer_chars: usize,
    pub tools: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            probe: Duration::from_secs(10),
            start: Duration::from_secs(60),
            list: Duration::from_secs(30),
            call: Duration::from_secs(120),
            message_bytes: 8 * 1024 * 1024,
            answer_chars: 100_000,
            tools: 200,
        }
    }
}
