use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use lumen_core::{Error, Result};
use url::Url;

const MAX_BYTES: usize = 5 * 1024 * 1024;
const MAX_REDIRECTS: usize = 3;

pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || a == 0
                || (a == 100 && (64..128).contains(&b))
                || (a == 198 && (b == 18 || b == 19))
                || a >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80)
        }
    }
}

async fn resolve_public(url: &Url) -> Result<(String, SocketAddr)> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Error::Invalid(format!("unsupported scheme in {url}")));
    }
    let host = url
        .host_str()
        .ok_or_else(|| Error::Invalid(format!("no host in {url}")))?
        .to_string();
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.trim_matches(['[', ']']), port))
        .await
        .map_err(|e| Error::Upstream(format!("dns {host}: {e}")))?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|a| !is_public(a.ip())) {
        return Err(Error::Invalid(format!(
            "{host} resolves to a private or reserved address"
        )));
    }
    Ok((host, addrs[0]))
}

fn upstream(e: reqwest::Error) -> Error {
    let e = e.without_url();
    let mut text = e.to_string();
    let mut source = std::error::Error::source(&e);
    while let Some(cause) = source {
        text = format!("{text}: {cause}");
        source = cause.source();
    }
    Error::Upstream(text)
}

pub async fn fetch_public(raw: &str) -> Result<(String, String)> {
    let mut url = Url::parse(raw).map_err(|e| Error::Invalid(format!("{raw}: {e}")))?;
    for _ in 0..=MAX_REDIRECTS {
        let (host, addr) = resolve_public(&url).await?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(20))
            .resolve(&host, addr)
            .user_agent("lumen-ingest")
            .build()
            .map_err(|e| Error::Upstream(e.to_string()))?;
        let response = client.get(url.clone()).send().await.map_err(upstream)?;
        if response.status().is_redirection() {
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| Error::Upstream("redirect without location".into()))?;
            url = url
                .join(location)
                .map_err(|e| Error::Invalid(e.to_string()))?;
            continue;
        }
        if !response.status().is_success() {
            return Err(Error::Upstream(format!("HTTP {}", response.status())));
        }
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        let bytes = response.bytes().await.map_err(upstream)?;
        if bytes.len() > MAX_BYTES {
            return Err(Error::Invalid(format!("page exceeds {MAX_BYTES} bytes")));
        }
        return Ok((content_type, String::from_utf8_lossy(&bytes).into_owned()));
    }
    Err(Error::Upstream(format!("too many redirects for {raw}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_private_ranges() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
            "0.0.0.0",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip} should be blocked");
        }
        for ip in ["93.184.216.34", "2606:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip} should be allowed");
        }
    }

    #[tokio::test]
    async fn refuses_loopback_urls() {
        assert!(fetch_public("http://127.0.0.1:9/x").await.is_err());
        assert!(fetch_public("http://localhost/x").await.is_err());
        assert!(fetch_public("file:///etc/passwd").await.is_err());
    }
}
