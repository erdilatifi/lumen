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
const PART: usize = 2400;
const PARTS: &str = "\u{1}parts:";
const EDGE: char = '.';
pub(crate) const PART_GONE: &str =
    "part of the saved sign-in of this tool server is missing; sign in again";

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
        if secret.expose().starts_with(PARTS) {
            return Err(Error::Invalid(
                "this key cannot be kept: it begins like an entry that Lumen writes itself".into(),
            ));
        }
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

    pub fn keep_sign_in(&self, secret: &Secret) -> Result<(SecretRef, SecretPlace)> {
        let name = SecretRef::new();
        let place = self.replace(&name, secret)?;
        Ok((name, place))
    }

    pub fn replace(&self, name: &SecretRef, secret: &Secret) -> Result<SecretPlace> {
        if let Some(keychain) = &self.keychain {
            match replace_in_parts(keychain.as_ref(), name, secret) {
                Ok(()) => {
                    self.memory.remove(name)?;
                    return Ok(SecretPlace::Keychain);
                }
                Err(e) => tracing::warn!("a sign-in is kept only until Lumen closes: {e}"),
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
            Some(keychain) => read_whole(keychain.as_ref(), name),
            None => Err(Error::Storage(
                "the keychain of this computer cannot be used now, so a key saved in it earlier cannot be read"
                    .into(),
            )),
        }
    }

    pub fn remove(&self, name: &SecretRef) -> Result<()> {
        let in_memory = self.memory.remove(name)?;
        match &self.keychain {
            Some(keychain) => match remove_whole(keychain.as_ref(), name) {
                Err(e) if in_memory => {
                    tracing::warn!("an earlier key may still be in the keychain: {e}");
                    Ok(())
                }
                removed => removed,
            },
            None if in_memory => Ok(()),
            None => Err(Error::Storage(
                "the keychain of this computer cannot be used now, so a key saved in it earlier was not removed"
                    .into(),
            )),
        }
    }
}

fn replace_in_parts(keychain: &dyn SecretStore, name: &SecretRef, secret: &Secret) -> Result<()> {
    let earlier = keychain.read(name)?;
    save_in_parts(keychain, name, secret)?;
    if let Some(earlier) = earlier
        && let Err(error) = remove_all(keychain, &parts_named(&earlier))
    {
        tracing::warn!(%error, "parts of an earlier sign-in were not removed");
    }
    Ok(())
}

fn remove_whole(keychain: &dyn SecretStore, name: &SecretRef) -> Result<()> {
    if let Some(entry) = keychain.read(name)? {
        remove_all(keychain, &parts_named(&entry))?;
    }
    keychain.remove(name).map(drop)
}

fn save_in_parts(keychain: &dyn SecretStore, name: &SecretRef, secret: &Secret) -> Result<()> {
    let text = secret.expose();
    if text.len() <= PART {
        return keychain.save(name, secret);
    }
    let mut saved = Vec::new();
    let result = split(text).into_iter().try_for_each(|part| {
        let part_name = SecretRef::new();
        let part = Secret::new(format!("{EDGE}{part}{EDGE}"))?;
        keychain.save(&part_name, &part)?;
        saved.push(part_name);
        Ok(())
    });
    let result = result.and_then(|()| {
        let names: Vec<_> = saved.iter().map(SecretRef::as_str).collect();
        keychain.save(name, &Secret::new(format!("{PARTS}{}", names.join(",")))?)
    });
    if result.is_err()
        && let Err(error) = remove_all(keychain, &saved)
    {
        tracing::warn!(%error, "parts of a sign-in were not removed");
    }
    result
}

fn split(mut text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    while !text.is_empty() {
        let (part, rest) = text.split_at(text.floor_char_boundary(PART));
        parts.push(part);
        text = rest;
    }
    parts
}

fn parts_named(entry: &Secret) -> Vec<SecretRef> {
    let names = entry.expose().strip_prefix(PARTS).unwrap_or_default();
    names
        .split(',')
        .filter_map(|name| SecretRef::stored(name.to_owned()))
        .collect()
}

fn read_whole(keychain: &dyn SecretStore, name: &SecretRef) -> Result<Option<Secret>> {
    let Some(entry) = keychain.read(name)? else {
        return Ok(None);
    };
    if !entry.expose().starts_with(PARTS) {
        return Ok(Some(entry));
    }
    let mut whole = Zeroizing::new(String::new());
    for part_name in parts_named(&entry) {
        let part = keychain.read(&part_name)?;
        let inner = part
            .as_ref()
            .and_then(|part| part.expose().strip_prefix(EDGE)?.strip_suffix(EDGE));
        whole.push_str(inner.ok_or_else(|| Error::Invalid(PART_GONE.into()))?);
    }
    Secret::new(whole.as_str()).map(Some)
}

fn remove_all(keychain: &dyn SecretStore, names: &[SecretRef]) -> Result<()> {
    names
        .iter()
        .try_for_each(|name| keychain.remove(name).map(drop))
}

#[cfg(test)]
mod tests {
    use std::any::Any;

    use keyring_core::api::{Credential, CredentialApi};

    use super::*;

    const LIMIT: usize = 2560;

    #[derive(Debug, Default, Clone)]
    struct Limited {
        entries: Arc<Mutex<HashMap<String, Vec<u8>>>>,
        saves_left: Arc<Mutex<Option<usize>>>,
        reads_to_fail: Arc<Mutex<usize>>,
        name: String,
    }

    impl Limited {
        fn secrets(&self) -> Secrets {
            Secrets::with_keychain(Box::new(Keychain {
                store: Arc::new(self.clone()),
                modifiers: HashMap::new(),
            }))
        }

        fn count(&self) -> usize {
            self.entries.lock().unwrap().len()
        }

        fn drop_one_part(&self, head: &SecretRef) {
            let mut entries = self.entries.lock().unwrap();
            let part = entries.keys().find(|name| *name != head.as_str()).cloned();
            entries.remove(&part.unwrap());
        }
    }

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
            name: &str,
            _: Option<&HashMap<&str, &str>>,
        ) -> keyring_core::Result<keyring_core::Entry> {
            Ok(keyring_core::Entry::new_with_credential(Arc::new(
                Limited {
                    name: name.to_owned(),
                    ..self.clone()
                },
            )))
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
            if let Some(left) = self.saves_left.lock().unwrap().as_mut() {
                if *left == 0 {
                    return Err(keyring_core::Error::NoStorageAccess("locked".into()));
                }
                *left -= 1;
            }
            let mut entries = self.entries.lock().unwrap();
            entries.insert(self.name.clone(), secret.to_vec());
            Ok(())
        }

        fn get_secret(&self) -> keyring_core::Result<Vec<u8>> {
            let mut to_fail = self.reads_to_fail.lock().unwrap();
            if *to_fail > 0 {
                *to_fail -= 1;
                return Err(keyring_core::Error::NoStorageAccess("locked".into()));
            }
            let entries = self.entries.lock().unwrap();
            entries
                .get(&self.name)
                .cloned()
                .ok_or(keyring_core::Error::NoEntry)
        }

        fn delete_credential(&self) -> keyring_core::Result<()> {
            let mut entries = self.entries.lock().unwrap();
            let removed = entries.remove(&self.name);
            removed.map(drop).ok_or(keyring_core::Error::NoEntry)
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
        let secrets = Limited::default().secrets();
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

    fn sign_in_of(length: usize) -> Secret {
        let text = "{\"token\": \"é \"} ".repeat(length / 10);
        Secret::new(text).unwrap()
    }

    #[test]
    fn a_long_sign_in_is_kept_in_parts_and_read_after_a_restart() {
        let keychain = Limited::default();
        let long = sign_in_of(6000);
        let (name, place) = keychain.secrets().keep_sign_in(&long).unwrap();
        assert_eq!(place, SecretPlace::Keychain);
        assert!(keychain.count() > 2);
        let read = keychain.secrets().read(&name).unwrap().unwrap();
        assert_eq!(read.expose(), long.expose());
    }

    #[test]
    fn a_replaced_or_removed_sign_in_leaves_no_old_part() {
        let keychain = Limited::default();
        let secrets = keychain.secrets();
        let (mut name, _) = secrets.keep_sign_in(&sign_in_of(6000)).unwrap();
        for length in [12_000, 3000, 100] {
            let sign_in = sign_in_of(length);
            let (next, _) = secrets.keep_sign_in(&sign_in).unwrap();
            secrets.remove(&name).unwrap();
            name = next;
            let entries = match sign_in.expose().len() {
                short if short <= PART => 1,
                _ => split(sign_in.expose()).len() + 1,
            };
            assert_eq!(keychain.count(), entries, "{length}");
        }
        let (long, _) = secrets.keep_sign_in(&sign_in_of(6000)).unwrap();
        secrets.remove(&long).unwrap();
        secrets.remove(&name).unwrap();
        assert_eq!(keychain.count(), 0);
    }

    #[test]
    fn a_sign_in_that_cannot_be_read_is_not_half_removed() {
        let keychain = Limited::default();
        let secrets = keychain.secrets();
        let (name, _) = secrets.keep_sign_in(&sign_in_of(6000)).unwrap();
        let kept = keychain.count();
        *keychain.reads_to_fail.lock().unwrap() = 1;
        secrets.remove(&name).unwrap_err();
        assert_eq!(keychain.count(), kept);
        secrets.remove(&name).unwrap();
        assert_eq!(keychain.count(), 0);
    }

    #[test]
    fn a_key_that_looks_like_a_list_of_parts_is_refused() {
        let keychain = Limited::default();
        let secrets = keychain.secrets();
        let typed = Secret::new(format!("{PARTS}sk-marked")).unwrap();
        let error = secrets.keep(&typed).unwrap_err();
        assert!(matches!(error, Error::Invalid(_)), "{error}");
        assert!(!error.to_string().contains("sk-marked"), "{error}");
        assert_eq!(keychain.count(), 0);
        assert!(secrets.memory.entries().is_empty());
    }

    #[test]
    fn a_missing_part_asks_for_a_new_sign_in() {
        let keychain = Limited::default();
        let secrets = keychain.secrets();
        let (name, _) = secrets.keep_sign_in(&sign_in_of(6000)).unwrap();
        keychain.drop_one_part(&name);
        let error = secrets.read(&name).unwrap_err().to_string();
        assert!(error.contains("sign in again"), "{error}");
        secrets.remove(&name).unwrap();
        assert_eq!(keychain.count(), 0);
    }

    #[test]
    fn a_keychain_that_fails_half_way_keeps_no_part() {
        for saves in [1, 3] {
            let keychain = Limited::default();
            *keychain.saves_left.lock().unwrap() = Some(saves);
            let secrets = keychain.secrets();
            let long = sign_in_of(6000);
            let (name, place) = secrets.keep_sign_in(&long).unwrap();
            assert_eq!(place, SecretPlace::UntilClosed);
            assert_eq!(keychain.count(), 0, "after {saves} saves");
            assert_eq!(
                secrets.read(&name).unwrap().unwrap().expose(),
                long.expose()
            );
        }
    }
}
