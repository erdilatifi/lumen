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
    #[error("{}", told("model: ", .0))]
    Model(String),
    #[error("{}", told("storage: ", .0))]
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
    #[error("{}", told("", .0))]
    Io(std::io::Error),
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

const FULL_DISK: [&str; 4] = [
    "No space left on device",
    "database or disk is full",
    "not enough space on the disk",
    "Disk quota exceeded",
];

const WINDOWS_FULL_DISK: [&str; 2] = ["(os error 112)", "(os error 39)"];

impl Error {
    pub fn is_full_disk(&self) -> bool {
        names_full_disk(&self.to_string())
    }
}

fn names_full_disk(cause: &str) -> bool {
    let windows: &[&str] = if cfg!(windows) {
        &WINDOWS_FULL_DISK
    } else {
        &[]
    };
    FULL_DISK
        .iter()
        .chain(windows)
        .any(|sign| cause.contains(sign))
}

fn told(label: &str, cause: &dyn std::fmt::Display) -> String {
    let cause = cause.to_string();
    if names_full_disk(&cause) && !cause.contains("the disk is full") {
        format!(
            "the disk is full: free some space on it and try again; what was stored before is kept ({cause})"
        )
    } else {
        format!("{label}{cause}")
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::Error;
    use std::error::Error as _;

    #[test]
    fn a_full_disk_is_said_plainly_and_once() {
        let written = Error::from(std::io::Error::other(
            "No space left on device (os error 28)",
        ));
        let stored = Error::Storage("database or disk is full".into());
        let again = Error::Model(format!("cannot save model.onnx: {written}"));
        for error in [written, stored, again] {
            let said = error.to_string();
            assert!(said.contains("the disk is full: free some space"), "{said}");
            assert_eq!(said.matches("the disk is full").count(), 1, "{said}");
        }
        assert_eq!(
            Error::Storage("no such table".into()).to_string(),
            "storage: no such table"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_full_disk_is_known_by_its_number_when_windows_speaks_another_language() {
        for number in [112, 39] {
            let error = Error::from(std::io::Error::other(format!(
                "Es steht nicht genug Speicherplatz zur Verfügung. (os error {number})"
            )));
            assert!(error.is_full_disk(), "{error}");
            assert!(error.to_string().starts_with("the disk is full"), "{error}");
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn the_number_of_a_full_windows_disk_means_something_else_here() {
        let error = Error::from(std::io::Error::other("Host is down (os error 112)"));
        assert!(!error.is_full_disk(), "{error}");
    }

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
