use std::fmt;
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use lumen_core::{Error, Result};
use url::Host;
use zeroize::Zeroizing;

use super::{LlmClient, Provider, ProviderConfig, client_error, http_builder};
use crate::capability::{ModelAbilities, probe_abilities};
use crate::catalogue::CatalogueEntry;
use crate::same_machine::{Allowed, Only, loopback, system_lookup};

#[derive(Debug, Clone, Copy)]
pub enum Reach {
    Configured,
    ThisMachine,
    Only(Allowed),
}

#[derive(Clone)]
pub struct Connection {
    pub id: String,
    pub config: ProviderConfig,
    pub key: Option<Zeroizing<String>>,
    pub reach: Reach,
}

impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("id", &self.id)
            .field("config", &self.config)
            .field("reach", &self.reach)
            .finish_non_exhaustive()
    }
}

impl Connection {
    pub fn check(&self) -> Result<()> {
        self.open().map(drop)
    }

    pub async fn test(&self, listed: Option<&CatalogueEntry>) -> Result<ModelAbilities> {
        let provider = self.open()?;
        let key = self.key.as_ref().map(|k| k.as_str());
        Ok(probe_abilities(&provider.http, &self.config, key, listed).await)
    }

    fn open(&self) -> Result<Provider> {
        let allowed = match self.reach {
            Reach::Configured => None,
            Reach::ThisMachine => Some(loopback as Allowed),
            Reach::Only(allowed) => Some(allowed),
        };
        let config = ProviderConfig {
            api_key_env: None,
            ..self.config.clone()
        };
        let local = match self.reach {
            Reach::Configured => config.is_local(),
            Reach::ThisMachine => true,
            Reach::Only(_) => false,
        };
        let mut provider = Provider::new(config, local, None)?;
        if let Some(allowed) = allowed {
            refuse_literal(&self.config.base_url, allowed)?;
            provider.http = http_builder(local)
                .timeout(Duration::from_secs(self.config.timeout_secs))
                .no_proxy()
                .dns_resolver(Arc::new(Only {
                    allowed,
                    lookup: system_lookup,
                }))
                .build()
                .map_err(client_error)?;
        }
        Ok(Provider {
            id: self.id.clone(),
            connection: true,
            api_key: self.key.clone(),
            local: local && !runs_in_the_cloud(&self.config.model),
            ..provider
        })
    }
}

fn runs_in_the_cloud(model: &str) -> bool {
    model.ends_with("-cloud") || model.ends_with(":cloud")
}

fn refuse_literal(url: &str, allowed: Allowed) -> Result<()> {
    let url = url::Url::parse(url)
        .map_err(|e| Error::Invalid(format!("the address of a connection is not valid: {e}")))?;
    let refused = match url.host() {
        Some(Host::Ipv4(ip)) => !allowed(ip.into()),
        Some(Host::Ipv6(ip)) => !allowed(ip.into()),
        Some(Host::Domain(_)) => false,
        None => true,
    };
    if refused {
        return Err(Error::Invalid(
            "a connection may not use an address inside a private network".into(),
        ));
    }
    Ok(())
}

impl LlmClient {
    pub fn connect(&self, connection: &Connection) -> Result<()> {
        let provider = Arc::new(connection.open()?);
        let mut connections = self
            .connections
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        match connections.iter_mut().find(|p| p.id == provider.id) {
            Some(old) => *old = provider,
            None => connections.push(provider),
        }
        Ok(())
    }

    pub fn disconnect(&self, id: &str) {
        self.connections
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|p| p.id != id);
    }
}

#[cfg(test)]
mod tests;
