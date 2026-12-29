#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("configuration: {0}")]
    Config(String),
    #[error("model: {0}")]
    Model(String),
    #[error("storage: {0}")]
    Storage(String),
    #[error("llm policy: {0}")]
    Policy(String),
    #[error("{0}")]
    SpendingLimit(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("upstream: {0}")]
    Upstream(String),
    #[error(
        "no model connected: add a provider API key to .env or start a local model server, then try again"
    )]
    NoModel,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::Error;
    use std::error::Error as _;

    #[test]
    fn io_errors_name_their_cause_once() {
        let error = Error::from(std::io::Error::other("path does/not/exist is missing"));
        let mut chain = vec![error.to_string()];
        let mut source = error.source();
        while let Some(cause) = source {
            chain.push(cause.to_string());
            source = cause.source();
        }
        assert_eq!(chain, ["path does/not/exist is missing"]);
    }
}
