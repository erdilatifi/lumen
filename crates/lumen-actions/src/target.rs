use crate::class::Class;
use std::fmt;
use thiserror::Error;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TargetError {
    #[error("not a plain path inside the project")]
    NotAProjectPath,
    #[error("not an http or https address")]
    NotAWebAddress,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectPath(String);

impl ProjectPath {
    pub fn new(path: &str) -> Result<Self, TargetError> {
        let unsafe_char = |c: char| matches!(c, '\\' | ':') || c.is_control();
        let unsafe_part = |part: &str| {
            part.is_empty()
                || part.ends_with(['.', ' '])
                || is_windows_device(part)
                || is_windows_short_name(part)
        };
        if path.contains(unsafe_char) || path.split('/').any(unsafe_part) {
            return Err(TargetError::NotAProjectPath);
        }
        Ok(Self(path.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_windows_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end_matches(' ');
    let name = stem.to_ascii_uppercase();
    let is_port = |port: &str| {
        name.strip_prefix(port).is_some_and(|number| {
            let mut chars = number.chars();
            matches!(chars.next(), Some('0'..='9' | '¹' | '²' | '³')) && chars.next().is_none()
        })
    };
    matches!(
        name.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || is_port("COM")
        || is_port("LPT")
}

fn is_windows_short_name(part: &str) -> bool {
    let (stem, extension) = part.split_once('.').unwrap_or((part, ""));
    let numbered = stem.rsplit_once('~').is_some_and(|(_, number)| {
        !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
    });
    numbered && stem.chars().count() <= 8 && extension.chars().count() <= 3
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebAddress(Url);

impl WebAddress {
    pub fn new(address: &str) -> Result<Self, TargetError> {
        Url::parse(address)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .map(Self)
            .ok_or(TargetError::NotAWebAddress)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    fn without_login(&self) -> String {
        let mut url = self.0.clone();
        if !url.username().is_empty() || url.password().is_some() {
            let _ = url.set_password(None);
            let _ = url.set_username("***");
        }
        url.into()
    }

    fn recorded(&self) -> String {
        without_secrets(self.0.clone())
    }

    fn site(&self) -> String {
        self.0.origin().ascii_serialization()
    }
}

fn without_secrets(mut url: Url) -> String {
    let _ = url.set_password(None);
    let _ = url.set_username("");
    url.set_query(None);
    url.set_fragment(None);
    url.into()
}

fn before_details(address: &str) -> &str {
    let start = usize::from(address.starts_with('#'));
    match address[start..].find(['?', '#']) {
        Some(end) => &address[..start + end],
        None => address,
    }
}

fn without_login(address: &str) -> String {
    let host = address
        .find("//")
        .filter(|at| *at == 0 || address[..*at].ends_with(':'))
        .map_or(0, |at| at + 2);
    let (scheme, rest) = address.split_at(host);
    let end = rest.find('/').unwrap_or(rest.len());
    match rest[..end].rfind('@') {
        Some(at) if host > 0 || (rest[..at].contains(':') && !rest.starts_with("mailto:")) => {
            format!("{scheme}{}", &rest[at + 1..])
        }
        _ => address.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Project(ProjectPath),
    ProjectMove { from: ProjectPath, to: ProjectPath },
    ProjectItem { kind: String, id: String },
    Web(WebAddress),
    OutsideFile(String),
    Service { name: String, address: String },
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Target::Project(path) => write!(f, "project file {}", path.as_str()),
            Target::ProjectMove { from, to } => {
                write!(f, "project file {} to {}", from.as_str(), to.as_str())
            }
            Target::ProjectItem { kind, id } => write!(f, "{kind} {id} of the project"),
            Target::Web(address) => f.write_str(&address.without_login()),
            Target::OutsideFile(path) => write!(f, "file outside the project {path}"),
            Target::Service { name, address } => write!(f, "{name}: {address}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Project,
    Site(String),
    OutsideFile(String),
    Service(String),
}

impl Target {
    pub fn recorded(&self) -> String {
        match self {
            Target::Web(address) => address.recorded(),
            Target::Service { name, address } => match Url::parse(address) {
                Ok(url) if url.has_host() => format!("{name}: {}", without_secrets(url)),
                _ => format!("{name}: {}", without_login(before_details(address))),
            },
            Target::Project(_)
            | Target::ProjectMove { .. }
            | Target::ProjectItem { .. }
            | Target::OutsideFile(_) => self.to_string(),
        }
    }

    pub fn place(&self) -> Place {
        match self {
            Target::Project(_) | Target::ProjectMove { .. } | Target::ProjectItem { .. } => {
                Place::Project
            }
            Target::Web(address) => Place::Site(address.site()),
            Target::OutsideFile(path) => Place::OutsideFile(path.clone()),
            Target::Service { name, .. } => Place::Service(name.clone()),
        }
    }

    pub(crate) fn least_class(&self) -> Class {
        match self {
            Target::Project(_) | Target::ProjectItem { .. } => Class::ReadInside,
            Target::ProjectMove { .. } => Class::Undoable,
            Target::Web(_) | Target::OutsideFile(_) | Target::Service { .. } => Class::ReadOutside,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_paths_are_project_paths() {
        for path in [
            "a",
            "notes/a.md",
            ".gitignore",
            "a b/..c",
            "日本/é.txt",
            "console",
            "com10",
            "COM",
            "lpt",
            "com¹0",
            "com⁴",
            "nullable.md",
            "a.nul",
            "a~b",
            "notes.txt~",
            "~1x",
            "longname~1",
            "a~1.html",
        ] {
            assert_eq!(ProjectPath::new(path).unwrap().as_str(), path);
        }
    }

    #[test]
    fn paths_that_can_leave_the_project_are_refused() {
        for path in [
            "",
            "/etc/passwd",
            "..",
            "../a",
            "a/../../b",
            "a/./b",
            "a//b",
            "a/",
            "a/.. /b",
            "a/.../b",
            "..\\a",
            "\\\\host\\share",
            "C:/a",
            "C:a",
            "a.md:stream",
            "a\0b",
            "a\nb",
            "NUL",
            "aux",
            "notes/COM1.txt",
            "GIT~1",
            "git~1/config",
            "notes/PROGRA~1.TXT",
            "a~12.b",
        ] {
            assert_eq!(
                ProjectPath::new(path),
                Err(TargetError::NotAProjectPath),
                "{path:?}"
            );
        }
    }

    #[test]
    fn windows_device_names_are_refused_everywhere() {
        let plain = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].map(String::from);
        let numbered = ["COM", "LPT"].into_iter().flat_map(|port| {
            "0123456789¹²³"
                .chars()
                .map(move |number| format!("{port}{number}"))
        });
        for name in plain.into_iter().chain(numbered) {
            for path in [
                name.clone(),
                name.to_lowercase(),
                format!("{name}.txt"),
                format!("{name}.tar.gz"),
                format!("{name}  .txt"),
                format!("notes/{name}"),
                format!("{name}/a.md"),
            ] {
                assert_eq!(
                    ProjectPath::new(&path),
                    Err(TargetError::NotAProjectPath),
                    "{path:?}"
                );
            }
        }
    }

    #[test]
    fn the_place_of_a_page_is_the_site_that_is_really_contacted() {
        for (address, site) in [
            ("https://a.example/x?y=1", "https://a.example"),
            ("https://A.example:443/", "https://a.example"),
            ("https://a.example:8443/", "https://a.example:8443"),
            ("http://a.example/", "http://a.example"),
            ("https://a.example@b.example/", "https://b.example"),
            ("https://a.example\\@b.example/", "https://a.example"),
            (
                "https://a.example.b.example/",
                "https://a.example.b.example",
            ),
        ] {
            let target = Target::Web(WebAddress::new(address).unwrap());
            assert_eq!(target.place(), Place::Site(site.to_owned()), "{address}");
        }
    }

    #[test]
    fn a_login_in_an_address_is_not_written_out() {
        for (address, shown) in [
            (
                "https://ann:pa55@a.example/x?y=1",
                "https://***@a.example/x?y=1",
            ),
            ("https://ann@a.example/", "https://***@a.example/"),
            ("https://:pa55@a.example/", "https://***@a.example/"),
            ("https://a.example/x?y=1", "https://a.example/x?y=1"),
        ] {
            let target = Target::Web(WebAddress::new(address).unwrap());
            assert_eq!(target.to_string(), shown);
        }
    }

    #[test]
    fn a_recorded_address_has_no_login_query_or_fragment() {
        let service = |address: &str| Target::Service {
            name: "files".into(),
            address: address.into(),
        };
        for address in [
            "https://a.example/x",
            "https://a.example/x?token=s3cret",
            "https://a.example/x#s3cret",
            "https://ann:s3cret@a.example/x",
            "https://s3cret@a.example/x?a=s3cret#s3cret",
        ] {
            let page = Target::Web(WebAddress::new(address).unwrap());
            assert_eq!(page.recorded(), "https://a.example/x", "{address}");
            let recorded = service(address).recorded();
            assert_eq!(recorded, "files: https://a.example/x", "{address}");
        }
        for (address, recorded) in [
            ("mailto:ann@a.example?body=s3cret", "mailto:ann@a.example"),
            ("ann@a.example", "ann@a.example"),
            ("#general", "#general"),
            ("#general?key=s3cret", "#general"),
            ("files.example/x?token=s3cret", "files.example/x"),
            ("files.example/x#s3cret", "files.example/x"),
            ("?token=s3cret", ""),
            ("//ann:s3cret@files.example/x", "//files.example/x"),
            ("//s3cret@files.example/x@y", "//files.example/x@y"),
            (
                "https://ann:s3cret@files example/x",
                "https://files example/x",
            ),
            ("ann:s3cret@files.example/x", "files.example/x"),
            ("ann:s3cret@files.example/x//y", "files.example/x//y"),
            ("files.example/ann@a.example", "files.example/ann@a.example"),
        ] {
            let expected = format!("files: {recorded}");
            assert_eq!(service(address).recorded(), expected);
        }
    }

    #[test]
    fn only_web_addresses_are_web_addresses() {
        for address in [
            "",
            "a.example",
            "file:///etc/passwd",
            "data:,x",
            "javascript:x",
        ] {
            assert_eq!(
                WebAddress::new(address),
                Err(TargetError::NotAWebAddress),
                "{address}"
            );
        }
    }
}
