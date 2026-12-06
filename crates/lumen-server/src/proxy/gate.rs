use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use uuid::Uuid;

use super::ProxyState;
use super::error::ProxyError;

pub const TOKEN_ENV: &str = "LUMEN_PROXY_TOKEN";
pub const TOKEN_FILE: &str = "proxy.token";
const LOCAL_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];
const OPEN_PATHS: [&str; 1] = ["/healthz"];

pub struct Token {
    pub value: String,
    pub path: Option<PathBuf>,
    pub created: bool,
}

pub async fn gate(State(state): State<Arc<ProxyState>>, request: Request, next: Next) -> Response {
    match admit(&state, request.headers(), request.uri().path()) {
        Ok(()) => next.run(request).await,
        Err(e) => e.into_response(),
    }
}

fn admit(state: &ProxyState, headers: &HeaderMap, path: &str) -> Result<(), ProxyError> {
    check_host(headers, &state.config.allow_hosts)?;
    check_origin(headers, &state.config.allow_origins)?;
    if OPEN_PATHS.contains(&path) {
        return Ok(());
    }
    check_token(headers, &state.config.token)
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn host_name(raw: &str) -> Option<String> {
    let name = match raw.strip_prefix('[') {
        Some(rest) => {
            let end = rest.find(']')?;
            let port = &rest[end + 1..];
            if !port.is_empty() && !port.strip_prefix(':').is_some_and(all_digits) {
                return None;
            }
            &raw[..end + 2]
        }
        None => match raw.split_once(':') {
            Some((host, port)) if all_digits(port) => host,
            Some(_) => return None,
            None => raw,
        },
    };
    (!name.is_empty()).then(|| name.to_ascii_lowercase())
}

fn check_host(headers: &HeaderMap, allow: &[String]) -> Result<(), ProxyError> {
    let mut values = headers.get_all(header::HOST).iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return Err(ProxyError::HostNotAllowed("(missing or repeated)".into()));
    };
    let raw = value.to_str().unwrap_or_default();
    let name = host_name(raw).ok_or_else(|| ProxyError::HostNotAllowed(raw.into()))?;
    if LOCAL_HOSTS.contains(&name.as_str()) || allow.iter().any(|h| h.eq_ignore_ascii_case(&name)) {
        Ok(())
    } else {
        Err(ProxyError::HostNotAllowed(name))
    }
}

fn check_origin(headers: &HeaderMap, allow: &[String]) -> Result<(), ProxyError> {
    for value in headers.get_all(header::ORIGIN) {
        let origin = value.to_str().unwrap_or("null");
        if origin == "null" || !allow.iter().any(|o| o.eq_ignore_ascii_case(origin)) {
            return Err(ProxyError::OriginNotAllowed(origin.into()));
        }
    }
    Ok(())
}

fn check_token(headers: &HeaderMap, token: &str) -> Result<(), ProxyError> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return Err(ProxyError::Unauthorized);
    };
    let value = value.to_str().map_err(|_| ProxyError::Unauthorized)?;
    let (scheme, given) = value.split_once(' ').ok_or(ProxyError::Unauthorized)?;
    if scheme.eq_ignore_ascii_case("bearer")
        && !given.starts_with(' ')
        && same(given.as_bytes(), token.as_bytes())
    {
        Ok(())
    } else {
        Err(ProxyError::Unauthorized)
    }
}

pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn generate() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub fn resolve_token(
    file: Option<&Path>,
    env: Option<String>,
    data_dir: &Path,
) -> Result<Token, ProxyError> {
    if let Some(path) = file {
        return read_token(path, false);
    }
    if let Some(value) = env.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
        return Ok(Token {
            value,
            path: None,
            created: false,
        });
    }
    let path = data_dir.join(TOKEN_FILE);
    if path.exists() {
        return read_token(&path, false);
    }
    let failed = |e: std::io::Error| {
        ProxyError::Startup(format!(
            "cannot write the proxy token to {}: {e}",
            path.display()
        ))
    };
    std::fs::create_dir_all(data_dir).map_err(failed)?;
    let value = generate();
    write_new(&path, &value).map_err(failed)?;
    Ok(Token {
        value,
        path: Some(path),
        created: true,
    })
}

pub fn rotate_token(file: Option<&Path>, data_dir: &Path) -> Result<Token, ProxyError> {
    let path = file.map_or_else(|| data_dir.join(TOKEN_FILE), Path::to_path_buf);
    let fresh = path.with_file_name(format!(
        "{}.new",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let failed = |e: std::io::Error| {
        ProxyError::Startup(format!(
            "cannot write the proxy token to {}: {e}",
            path.display()
        ))
    };
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    match std::fs::remove_file(&fresh) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(failed(e)),
        _ => {}
    }
    let value = generate();
    write_new(&fresh, &value)
        .and_then(|()| std::fs::rename(&fresh, &path))
        .map_err(failed)?;
    Ok(Token {
        value,
        path: Some(path),
        created: true,
    })
}

pub fn outside_profile_warning(path: &Path, profile: Option<&Path>) -> Option<String> {
    let folded = |p: &Path| {
        let absolute = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        PathBuf::from(absolute.to_string_lossy().to_lowercase())
    };
    let inside = profile.is_some_and(|home| folded(path).starts_with(folded(home)));
    (!inside).then(|| {
        format!(
            "warning: the proxy token file {} is outside %USERPROFILE%; it inherits that folder's ACL, so other users may read it",
            path.display()
        )
    })
}

fn read_token(path: &Path, created: bool) -> Result<Token, ProxyError> {
    let value = std::fs::read_to_string(path)
        .map_err(|e| {
            ProxyError::Startup(format!(
                "cannot read the proxy token {}: {e}",
                path.display()
            ))
        })?
        .trim()
        .to_string();
    Ok(Token {
        value,
        path: Some(path.to_path_buf()),
        created,
    })
}

fn write_new(path: &Path, value: &str) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(value.as_bytes())
}
