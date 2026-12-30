use lumen_actions::RecordKey;
use lumen_core::Result;
use lumen_store::{SecretRef, Store};
use uuid::Uuid;

use crate::secrets::{Secret, SecretPlace, Secrets};

const SETTING: &str = "action_record_key";

pub(super) fn record_key(store: &Store, secrets: &Secrets) -> Result<Option<RecordKey>> {
    let known = store.setting(SETTING)?;
    if let Some(key) = saved(known.clone(), secrets)? {
        return Ok(Some(key));
    }
    let new = Secret::new(format!(
        "{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    ))?;
    let (name, place) = secrets.keep(&new)?;
    if place == SecretPlace::UntilClosed {
        secrets.remove(&name)?;
        return Ok(None);
    }
    let agreed = store.agree_on_setting(SETTING, known.as_deref(), name.as_str());
    if !matches!(&agreed, Ok(agreed) if agreed == name.as_str()) {
        secrets.remove(&name)?;
    }
    saved(Some(agreed?), secrets)
}

fn saved(name: Option<String>, secrets: &Secrets) -> Result<Option<RecordKey>> {
    let Some(name) = name.and_then(SecretRef::stored) else {
        return Ok(None);
    };
    let secret = secrets.read(&name)?;
    Ok(secret.map(|secret| RecordKey::from_secret(secret.expose())))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use lumen_actions::{Action, Class, KeyedHash, ProjectPath, Target, Tool};

    use super::*;
    use crate::agent::tests::SharedKeychain;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, store)
    }

    fn hash_with(key: Option<RecordKey>) -> Option<KeyedHash> {
        let target = Target::Project(ProjectPath::new("a.md").unwrap());
        let action = Action::new(Tool::classified("write_note", Class::Undoable), target, "x");
        key.map(|key| action.keyed_hash(&key))
    }

    #[test]
    fn a_database_keeps_its_key_and_another_one_gets_another() {
        let keychain = SharedKeychain::default();
        let (_one, first) = store();
        let (_two, second) = store();
        let hash = |store: &Store| hash_with(record_key(store, &keychain.secrets()).unwrap());
        let made = hash(&first);
        assert!(made.is_some());
        assert_eq!(hash(&first), made);
        assert_ne!(hash(&second), made);
        assert_eq!(keychain.names().len(), 2);
    }

    #[test]
    fn the_database_holds_the_name_of_the_key_and_not_the_key() {
        let keychain = SharedKeychain::default();
        let (_dir, store) = store();
        record_key(&store, &keychain.secrets()).unwrap().unwrap();
        let name = store.setting(SETTING).unwrap().unwrap();
        let names = keychain.names();
        assert_eq!(
            names.iter().map(SecretRef::as_str).collect::<Vec<_>>(),
            [&name]
        );
        let key = keychain.secrets().read(&names[0]).unwrap().unwrap();
        assert!(!name.contains(key.expose()));
        assert_eq!(key.expose().len(), 64);
    }

    #[test]
    fn a_key_that_is_gone_is_replaced() {
        let (_dir, store) = store();
        let first = hash_with(record_key(&store, &SharedKeychain::default().secrets()).unwrap());
        let keychain = SharedKeychain::default();
        let second = hash_with(record_key(&store, &keychain.secrets()).unwrap());
        assert!(second.is_some());
        assert_ne!(first, second);
        assert_eq!(
            hash_with(record_key(&store, &keychain.secrets()).unwrap()),
            second
        );
    }

    #[test]
    fn two_processes_that_start_together_agree_on_one_key() {
        let keychain = SharedKeychain::default();
        let (dir, store) = store();
        let hashes = std::thread::scope(|scope| {
            let started = Arc::new(std::sync::Barrier::new(4));
            let running: Vec<_> = (0..4)
                .map(|_| {
                    let started = Arc::clone(&started);
                    let keychain = &keychain;
                    let store = Store::open(&dir.path().join("lumen.db")).unwrap();
                    scope.spawn(move || {
                        started.wait();
                        hash_with(record_key(&store, &keychain.secrets()).unwrap())
                    })
                })
                .collect();
            running
                .into_iter()
                .map(|thread| thread.join().unwrap())
                .collect::<Vec<_>>()
        });
        let agreed = hash_with(record_key(&store, &keychain.secrets()).unwrap());
        assert!(agreed.is_some());
        assert_eq!(hashes, vec![agreed; 4]);
        assert_eq!(keychain.names().len(), 1);
    }

    #[test]
    fn without_a_keychain_there_is_no_key_and_no_name_is_kept() {
        let (_dir, store) = store();
        assert!(record_key(&store, &Secrets::in_memory()).unwrap().is_none());
        assert_eq!(store.setting(SETTING).unwrap(), None);
    }
}
