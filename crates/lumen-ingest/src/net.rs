use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use lumen_core::{Error, Result, net::is_public};
use url::Url;

const MAX_BYTES: usize = 5 * 1024 * 1024;
const MAX_REDIRECTS: usize = 3;

async fn resolve(url: &Url, may_contact: fn(IpAddr) -> bool) -> Result<(String, SocketAddr)> {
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
    if addrs.is_empty() || addrs.iter().any(|a| !may_contact(a.ip())) {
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

#[derive(Debug, PartialEq, Eq)]
pub enum Fetched {
    Page { content_type: String, body: Vec<u8> },
    Moved(Url),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Redirects {
    Anywhere,
    SameSite,
}

pub async fn fetch_public(raw: &str) -> Result<(String, Vec<u8>)> {
    match fetch(raw, Redirects::Anywhere, is_public).await? {
        Fetched::Page { content_type, body } => Ok((content_type, body)),
        Fetched::Moved(to) => Err(Error::Upstream(format!("{raw} moved to {to}"))),
    }
}

pub async fn fetch_public_on_site(raw: &str) -> Result<Fetched> {
    fetch(raw, Redirects::SameSite, is_public).await
}

async fn fetch(
    raw: &str,
    redirects: Redirects,
    may_contact: fn(IpAddr) -> bool,
) -> Result<Fetched> {
    let mut url = Url::parse(raw).map_err(|e| Error::Invalid(format!("{raw}: {e}")))?;
    for _ in 0..=MAX_REDIRECTS {
        let (host, addr) = resolve(&url, may_contact).await?;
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
            let next = url
                .join(location)
                .map_err(|e| Error::Invalid(e.to_string()))?;
            if redirects == Redirects::SameSite && next.origin() != url.origin() {
                return Ok(Fetched::Moved(next));
            }
            url = next;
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
        return Ok(Fetched::Page { content_type, body });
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

    async fn site(answers: Vec<String>) -> (String, tokio::task::JoinHandle<usize>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let served = tokio::spawn(async move {
            let mut served = 0;
            for answer in answers {
                let next = tokio::time::timeout(Duration::from_secs(2), listener.accept()).await;
                let Ok(Ok((mut peer, _))) = next else {
                    break;
                };
                let _ = peer.read(&mut [0; 1024]).await;
                peer.write_all(answer.as_bytes()).await.unwrap();
                served += 1;
            }
            served
        });
        (url, served)
    }

    fn moved_to(place: &str) -> String {
        format!(
            "HTTP/1.1 302 Found\r\nlocation: {place}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
        )
    }

    #[tokio::test]
    async fn a_redirect_is_followed_on_the_same_site_and_reported_elsewhere() {
        let page = "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: 2\r\nconnection: close\r\n\r\nhi";
        let (other, other_served) = site(vec![page.into()]).await;
        let (first, _) = site(vec![moved_to("/next"), moved_to(&other)]).await;
        let anywhere = |_| true;
        let found = fetch(&first, Redirects::SameSite, anywhere).await.unwrap();
        assert_eq!(found, Fetched::Moved(Url::parse(&other).unwrap()));
        assert_eq!(other_served.await.unwrap(), 0);

        let (other, _) = site(vec![page.into()]).await;
        let (first, _) = site(vec![moved_to(&other)]).await;
        let found = fetch(&first, Redirects::Anywhere, anywhere).await.unwrap();
        let body = b"hi".to_vec();
        let content_type = "text/plain".into();
        assert_eq!(found, Fetched::Page { content_type, body });
    }

    #[tokio::test]
    async fn refuses_loopback_urls() {
        assert!(fetch_public_on_site("http://127.0.0.1:9/x").await.is_err());
        assert!(fetch_public("http://127.0.0.1:9/x").await.is_err());
        assert!(fetch_public("http://localhost/x").await.is_err());
        assert!(fetch_public("file:///etc/passwd").await.is_err());
    }
}
