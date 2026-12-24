use std::io;
use std::net::{IpAddr, SocketAddr};

use futures::future::BoxFuture;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use url::Host;

pub type Lookup = fn(String, u16) -> BoxFuture<'static, io::Result<Vec<SocketAddr>>>;

pub fn system_lookup(host: String, port: u16) -> BoxFuture<'static, io::Result<Vec<SocketAddr>>> {
    Box::pin(async move { Ok(tokio::net::lookup_host((host, port)).await?.collect()) })
}

pub type Allowed = fn(IpAddr) -> bool;

pub fn loopback(ip: IpAddr) -> bool {
    ip.is_loopback()
}

fn only(allowed: Allowed, host: &str, addresses: Vec<SocketAddr>) -> io::Result<Vec<SocketAddr>> {
    if addresses.is_empty() || addresses.iter().any(|a| !allowed(a.ip())) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{host} has an address that is not allowed here"),
        ));
    }
    Ok(addresses)
}

pub async fn is_same_machine(url: &str, lookup: Lookup) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        Some(Host::Domain(host)) => lookup(host.to_string(), 0)
            .await
            .and_then(|found| only(loopback, host, found))
            .is_ok(),
        None => false,
    }
}

pub struct Only {
    pub allowed: Allowed,
    pub lookup: Lookup,
}

impl Resolve for Only {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        let found = (self.lookup)(host.clone(), 0);
        let allowed = self.allowed;
        Box::pin(async move {
            let addresses = only(allowed, &host, found.await?)?;
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mixed(_: String, _: u16) -> BoxFuture<'static, io::Result<Vec<SocketAddr>>> {
        Box::pin(async {
            Ok(vec![
                SocketAddr::from(([127, 0, 0, 1], 0)),
                SocketAddr::from(([192, 0, 2, 7], 0)),
            ])
        })
    }

    fn nothing(_: String, _: u16) -> BoxFuture<'static, io::Result<Vec<SocketAddr>>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    #[tokio::test]
    async fn only_loopback_addresses_count_as_this_machine() {
        for url in [
            "http://127.0.0.1:11434/v1",
            "http://127.9.9.9/v1",
            "http://[::1]:8080/v1",
            "http://localhost:8080/v1",
        ] {
            assert!(is_same_machine(url, system_lookup).await, "{url}");
        }
        for url in [
            "http://192.168.1.20:11434/v1",
            "http://0.0.0.0:11434/v1",
            "http://[::ffff:192.0.2.7]/v1",
            "not a url",
        ] {
            assert!(!is_same_machine(url, system_lookup).await, "{url}");
        }
    }

    #[tokio::test]
    async fn a_name_with_any_other_address_or_none_is_not_this_machine() {
        assert!(!is_same_machine("http://judge.test/v1", mixed).await);
        assert!(!is_same_machine("http://judge.test/v1", nothing).await);
    }
}
