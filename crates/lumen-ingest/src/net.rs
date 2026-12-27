use std::net::SocketAddr;
use std::time::Duration;

use lumen_core::{Error, Result, net::is_public};
use url::Url;

const MAX_BYTES: usize = 5 * 1024 * 1024;
const MAX_REDIRECTS: usize = 3;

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

async fn read_capped(mut response: reqwest::Response, max: usize) -> Result<Vec<u8>> {
    let too_large = || Error::Invalid(format!("page exceeds {max} bytes"));
    if response.content_length().is_some_and(|n| n > max as u64) {
        return Err(too_large());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(upstream)? {
        if chunk.len() > max - body.len() {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

pub async fn fetch_public(raw: &str) -> Result<(String, Vec<u8>)> {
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
        let body = read_capped(response, MAX_BYTES).await?;
        return Ok((content_type, body));
    }
    Err(Error::Upstream(format!("too many redirects for {raw}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_page_that_never_ends_is_dropped_at_the_size_limit() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut peer, _) = listener.accept().await.unwrap();
            let _ = peer.read(&mut [0; 1024]).await;
            let head = b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n";
            let mut sent = peer.write_all(head).await;
            let chunk = format!("400\r\n{}\r\n", "a".repeat(1024));
            for _ in 0..4096 {
                if sent.is_err() {
                    return;
                }
                sent = peer.write_all(chunk.as_bytes()).await;
            }
            std::future::pending::<()>().await;
        });
        let response = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap()
            .get(url)
            .send()
            .await
            .unwrap();
        let error = read_capped(response, 1 << 16).await.unwrap_err();
        assert_eq!(error.to_string(), "invalid input: page exceeds 65536 bytes");
    }

    #[tokio::test]
    async fn refuses_loopback_urls() {
        assert!(fetch_public("http://127.0.0.1:9/x").await.is_err());
        assert!(fetch_public("http://localhost/x").await.is_err());
        assert!(fetch_public("file:///etc/passwd").await.is_err());
    }
}
