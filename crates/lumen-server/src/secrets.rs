use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use keyring_core::api::CredentialStoreApi;
use lumen_core::{Error, Result};
use lumen_store::SecretRef;
use serde::Serialize;
use utoipa::ToSchema;
use zeroize::Zeroizing;

const SERVICE: &str = "Lumen";

#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(text: impl Into<String>) -> Result<Self> {
        let text = Zeroizing::new(text.into());
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(Error::Invalid("the key is empty".into()));
        }
        Ok(Self(Zeroizing::new(trimmed.to_owned())))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(hidden)")
    }
}

pub trait SecretStore: Send + Sync {
    fn save(&self, name: &SecretRef, secret: &Secret) -> Result<()>;
    fn read(&self, name: &SecretRef) -> Result<Option<Secret>>;
    fn remove(&self, name: &SecretRef) -> Result<bool>;
}

#[derive(Default)]
pub struct MemorySecrets(Mutex<HashMap<SecretRef, Secret>>);

impl MemorySecrets {
    fn entries(&self) -> MutexGuard<'_, HashMap<SecretRef, Secret>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl SecretStore for MemorySecrets {
    fn save(&self, name: &SecretRef, secret: &Secret) -> Result<()> {
        self.entries().insert(name.clone(), secret.clone());
        Ok(())
    }

    fn read(&self, name: &SecretRef) -> Result<Option<Secret>> {
        Ok(self.entries().get(name).cloned())
    }

    fn remove(&self, name: &SecretRef) -> Result<bool> {
        Ok(self.entries().remove(name).is_some())
    }
}

pub struct Keychain {
    store: Arc<dyn CredentialStoreApi + Send + Sync>,
    modifiers: HashMap<&'static str, &'static str>,
}

fn refused(e: keyring_core::Error) -> Error {
    Error::Storage(format!(
        "Lumen could not use the keychain of this computer: {e}"
    ))
}

impl Keychain {
    #[cfg(target_os = "windows")]
    pub fn open() -> Result<Self> {
        Ok(Self {
            store: windows_native_keyring_store::Store::new().map_err(refused)?,
            modifiers: HashMap::from([("persistence", "Local")]),
        })
    }

    #[cfg(target_os = "macos")]
    pub fn open() -> Result<Self> {
        Ok(Self {
            store: apple_native_keyring_store::keychain::Store::new().map_err(refused)?,
            modifiers: HashMap::new(),
        })
    }

    #[cfg(target_os = "linux")]
    pub fn open() -> Result<Self> {
        Ok(Self {
            store: zbus_secret_service_keyring_store::Store::new().map_err(refused)?,
            modifiers: HashMap::from([("label", "Lumen")]),
        })
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    pub fn open() -> Result<Self> {
        Err(Error::Storage(
            "Lumen cannot use the keychain of this operating system".into(),
        ))
    }

    fn entry(&self, name: &SecretRef) -> Result<keyring_core::Entry> {
        self.store
            .build(SERVICE, name.as_str(), Some(&self.modifiers))
            .map_err(refused)
    }
}

impl SecretStore for Keychain {
    fn save(&self, name: &SecretRef, secret: &Secret) -> Result<()> {
        self.entry(name)?
            .set_secret(secret.expose().as_bytes())
            .map_err(|e| match e {
                keyring_core::Error::TooLong(_, limit) => Error::Invalid(format!(
                    "the key is too long: the keychain of this computer keeps at most {limit} bytes"
                )),
                e => refused(e),
            })
    }

    fn read(&self, name: &SecretRef) -> Result<Option<Secret>> {
        let bytes = match self.entry(name)?.get_secret() {
            Ok(bytes) => Zeroizing::new(bytes),
            Err(keyring_core::Error::NoEntry) => return Ok(None),
            Err(e) => return Err(refused(e)),
        };
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| Error::Storage("a key in the keychain is damaged".into()))?;
        Secret::new(text).map(Some)
    }

    fn remove(&self, name: &SecretRef) -> Result<bool> {
        match self.entry(name)?.delete_credential() {
            Ok(()) => Ok(true),
            Err(keyring_core::Error::NoEntry) => Ok(false),
            Err(e) => Err(refused(e)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SecretPlace {
    Keychain,
    UntilClosed,
}

impl SecretPlace {
    pub fn notice(self) -> Option<&'static str> {
        match self {
            Self::Keychain => None,
            Self::UntilClosed => Some(
                "Lumen could not use the keychain of this computer. It keeps this key only until Lumen closes, \
                 and you have to enter it again after that.",
            ),
        }
    }
}

pub struct Secrets {
    keychain: Option<Box<dyn SecretStore>>,
    memory: MemorySecrets,
}

impl Secrets {
    pub fn open() -> Self {
        match Keychain::open() {
            Ok(keychain) => Self::with_keychain(Box::new(keychain)),
            Err(e) => {
                tracing::warn!("keys are kept only until Lumen closes: {e}");
                Self::in_memory()
            }
        }
    }

    pub fn with_keychain(keychain: Box<dyn SecretStore>) -> Self {
        Self {
            keychain: Some(keychain),
            memory: MemorySecrets::default(),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            keychain: None,
            memory: MemorySecrets::default(),
        }
    }

    pub fn keep(&self, secret: &Secret) -> Result<(SecretRef, SecretPlace)> {
        let name = SecretRef::new();
        if let Some(keychain) = &self.keychain {
            match keychain.save(&name, secret) {
                Ok(()) => return Ok((name, SecretPlace::Keychain)),
                Err(e @ Error::Invalid(_)) => return Err(e),
                Err(e) => tracing::warn!("a key is kept only until Lumen closes: {e}"),
            }
        }
        self.memory.save(&name, secret)?;
        Ok((name, SecretPlace::UntilClosed))
    }

    pub fn replace(&self, name: &SecretRef, secret: &Secret) -> Result<SecretPlace> {
        if let Some(keychain) = &self.keychain {
            match keychain.save(name, secret) {
                Ok(()) => {
                    self.memory.remove(name)?;
                    return Ok(SecretPlace::Keychain);
                }
                Err(e) => tracing::warn!("a key is kept only until Lumen closes: {e}"),
            }
        }
        self.memory.save(name, secret)?;
        Ok(SecretPlace::UntilClosed)
    }

    pub fn read(&self, name: &SecretRef) -> Result<Option<Secret>> {
        if let Some(secret) = self.memory.read(name)? {
            return Ok(Some(secret));
        }
        match &self.keychain {
            Some(keychain) => keychain.read(name),
            None => Err(Error::Storage(
                "the keychain of this computer cannot be used now, so a key saved in it earlier cannot be read"
                    .into(),
            )),
        }
    }

    pub fn remove(&self, name: &SecretRef) -> Result<()> {
        let in_memory = self.memory.remove(name)?;
        match &self.keychain {
            Some(keychain) => match keychain.remove(name) {
                Err(e) if in_memory => {
                    tracing::warn!("an earlier key may still be in the keychain: {e}");
                    Ok(())
                }
                removed => removed.map(drop),
            },
            None if in_memory => Ok(()),
            None => Err(Error::Storage(
                "the keychain of this computer cannot be used now, so a key saved in it earlier was not removed"
                    .into(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::any::Any;

    use keyring_core::api::{Credential, CredentialApi};

    use super::*;

    const LIMIT: usize = 2560;

    #[derive(Debug)]
    struct Limited;

    impl CredentialStoreApi for Limited {
        fn vendor(&self) -> String {
            "test".into()
        }

        fn id(&self) -> String {
            "limited".into()
        }

        fn build(
            &self,
            _: &str,
            _: &str,
            _: Option<&HashMap<&str, &str>>,
        ) -> keyring_core::Result<keyring_core::Entry> {
            Ok(keyring_core::Entry::new_with_credential(Arc::new(Limited)))
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl CredentialApi for Limited {
        fn set_secret(&self, secret: &[u8]) -> keyring_core::Result<()> {
            if secret.len() > LIMIT {
                return Err(keyring_core::Error::TooLong("secret".into(), LIMIT as u32));
            }
            Ok(())
        }

        fn get_secret(&self) -> keyring_core::Result<Vec<u8>> {
            Err(keyring_core::Error::NoEntry)
        }

        fn delete_credential(&self) -> keyring_core::Result<()> {
            Err(keyring_core::Error::NoEntry)
        }

        fn get_credential(&self) -> keyring_core::Result<Option<Arc<Credential>>> {
            Ok(None)
        }

        fn get_specifiers(&self) -> Option<(String, String)> {
            None
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    #[test]
    fn a_key_too_long_for_the_keychain_is_refused_and_not_kept_in_memory() {
        let secrets = Secrets::with_keychain(Box::new(Keychain {
            store: Arc::new(Limited),
            modifiers: HashMap::new(),
        }));
        let longest = Secret::new("k".repeat(LIMIT)).unwrap();
        assert_eq!(secrets.keep(&longest).unwrap().1, SecretPlace::Keychain);

        let marked = "sk-marked-".repeat(LIMIT / 10 + 1);
        let error = secrets.keep(&Secret::new(marked).unwrap()).unwrap_err();
        assert!(matches!(error, Error::Invalid(_)), "{error}");
        let text = error.to_string();
        assert!(text.contains("too long") && text.contains("2560"), "{text}");
        assert!(!text.contains("sk-marked"), "{text}");
        assert!(secrets.memory.entries().is_empty());
    }
}
