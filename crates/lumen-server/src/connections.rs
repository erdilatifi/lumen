use std::sync::{Arc, PoisonError};

use lumen_core::{Error, Result};
use lumen_ingest::net::is_public;
use lumen_llm::{Ability, Catalogue, ModelAbilities, ProviderConfig, Reach};
use lumen_store::{
    Connection, ConnectionMethod, ConnectionStatus, LOCAL_WORKSPACE, NewConnection, SecretRef,
};
use reqwest::Url;
use zeroize::Zeroizing;

use crate::access::Caller;
use crate::engine::Engine;
use crate::proxy::upstream::is_loopback;
use crate::secrets::{Secret, SecretPlace, Secrets};

const KEY_IN_TEXT: &str = "the key may be entered only in its own field, not in the name, the provider, the address or the model";
const KEY_STARTS: [&str; 7] = ["sk-", "sk_", "gsk_", "xai-", "AIza", "AQ.", "lmn_"];
const KEY_LIKE_CHARS: usize = 20;
const KEY_GONE: &str = "Lumen has no key for this connection any more. Enter it again.";
const NOT_LIVE: &str =
    "Lumen cannot use this connection now. Enter its key again, or remove the connection.";
const KEY_KEPT: &str = "The connection is removed, but its key could not be deleted from the keychain of this computer.";

pub struct ConnectionInput {
    pub provider: String,
    pub label: Option<String>,
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub key: Option<Secret>,
}

#[derive(Default)]
pub struct ConnectionChange {
    pub label: Option<String>,
    pub model: Option<String>,
    pub key: Option<Secret>,
}

pub struct Saved {
    pub connection: Connection,
    pub notice: Option<&'static str>,
}

pub fn spawn(engine: Arc<Engine>) {
    tokio::spawn(async move {
        if let Err(error) = engine.load_connections().await {
            tracing::warn!(%error, "the saved connections cannot be read");
        }
    });
}

fn reach_of(address: &str) -> Result<Reach> {
    let url = Url::parse(address.trim())
        .map_err(|e| Error::Invalid(format!("the address of a connection is not valid: {e}")))?;
    if is_loopback(&url) {
        return Ok(Reach::ThisMachine);
    }
    if url.scheme() != "https" {
        return Err(Error::Invalid(
            "the address of an online connection must start with https://".into(),
        ));
    }
    Ok(Reach::Only(is_public))
}

fn refuse_key_like(texts: &[Option<&str>]) -> Result<()> {
    let is_word_end = |c: char| c.is_whitespace() || "/\"'`,;:=()[]<>".contains(c);
    let like_a_key = |word: &str| {
        word.len() >= KEY_LIKE_CHARS && KEY_STARTS.iter().any(|start| word.starts_with(start))
    };
    if texts
        .iter()
        .flatten()
        .any(|text| text.split(is_word_end).any(like_a_key))
    {
        return Err(Error::Invalid(KEY_IN_TEXT.into()));
    }
    Ok(())
}

fn refuse_key_in(key: &Secret, texts: &[Option<&str>]) -> Result<()> {
    let key = Zeroizing::new(key.expose().to_lowercase());
    if texts
        .iter()
        .flatten()
        .any(|text| text.to_lowercase().contains(key.as_str()))
    {
        return Err(Error::Invalid(KEY_IN_TEXT.into()));
    }
    Ok(())
}

impl Engine {
    async fn with_secrets<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&Secrets) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let engine = self.clone();
        tokio::task::spawn_blocking(move || work(engine.secrets.get_or_init(Secrets::open)))
            .await
            .map_err(|e| Error::Storage(e.to_string()))?
    }

    async fn keep_key(
        self: &Arc<Self>,
        key: Option<Secret>,
    ) -> Result<(Option<SecretRef>, Option<&'static str>)> {
        let Some(key) = key else {
            return Ok((None, None));
        };
        let (name, place) = self.with_secrets(move |s| s.keep(&key)).await?;
        Ok((Some(name), SecretPlace::notice(place)))
    }

    async fn drop_key(self: &Arc<Self>, name: Option<SecretRef>) -> Option<&'static str> {
        let name = name?;
        let removed = self.with_secrets(move |s| s.remove(&name)).await;
        removed
            .inspect_err(|error| tracing::warn!(%error, "a key was not removed"))
            .err()
            .map(|_| KEY_KEPT)
    }

    async fn key_of(self: &Arc<Self>, saved: &Connection) -> Result<Option<Secret>> {
        let key = match saved.secret_ref.clone() {
            Some(name) => self.with_secrets(move |s| s.read(&name)).await?,
            None => None,
        };
        if key.is_none() && saved.method != ConnectionMethod::Local {
            return Err(Error::Invalid(KEY_GONE.into()));
        }
        Ok(key)
    }

    fn model_config(
        &self,
        provider: &str,
        base_url: Option<&str>,
        model: Option<&str>,
    ) -> Result<(ProviderConfig, Reach)> {
        let listed = self.config.providers.iter().find(|p| p.name == provider);
        let mut config = match (listed, base_url, model) {
            (Some(listed), ..) => listed.clone(),
            (None, Some(url), Some(model)) => {
                ProviderConfig::openai(provider.into(), url.into(), model.into())
            }
            _ => {
                return Err(Error::Invalid(
                    "Lumen does not know this provider, so the connection needs an address and a model"
                        .into(),
                ));
            }
        };
        if let Some(model) = model {
            config.model = model.into();
        }
        let Some(url) = base_url else {
            return Ok((config, Reach::Configured));
        };
        config.base_url = url.into();
        Ok((config, reach_of(url)?))
    }

    fn opened(&self, saved: &Connection, key: Option<&Secret>) -> Result<lumen_llm::Connection> {
        let (mut config, reach) =
            self.model_config(&saved.provider, saved.base_url.as_deref(), saved.model())?;
        config.named_only = saved.status != ConnectionStatus::Working;
        Ok(lumen_llm::Connection {
            id: saved.id.clone(),
            config,
            key: key.map(|k| k.expose().to_owned().into()),
            reach,
        })
    }

    fn saved_connection(&self, id: &str) -> Result<Connection> {
        self.store
            .connection(LOCAL_WORKSPACE, id)?
            .ok_or_else(|| Error::NotFound(format!("connection '{id}'")))
    }

    fn go_live(
        &self,
        seen: &Connection,
        key: Option<&Secret>,
        found: Option<&ModelAbilities>,
    ) -> Result<Connection> {
        let _alone = self
            .connecting
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut saved = self.saved_connection(&seen.id)?;
        if (&saved.secret_ref, saved.model()) != (&seen.secret_ref, seen.model()) {
            return Ok(saved);
        }
        if let Some(found) = found {
            let works = found.text == Ability::Works && found.streaming == Ability::Works;
            let status = match works {
                true => ConnectionStatus::Working,
                false => ConnectionStatus::Failed,
            };
            let record = serde_json::to_value(found).map_err(|e| Error::Storage(e.to_string()))?;
            saved =
                self.store
                    .record_connection_check(LOCAL_WORKSPACE, &seen.id, status, &record)?;
        }
        self.llm.connect(&self.opened(&saved, key)?)?;
        Ok(saved)
    }

    fn catalogue(&self) -> Option<Catalogue> {
        let path = self.config.configs_dir.join("model-catalogue.yaml");
        Catalogue::parse(&std::fs::read_to_string(path).ok()?)
            .inspect_err(|error| tracing::warn!(%error, "the model catalogue cannot be read"))
            .ok()
    }

    fn models_allowed(&self) -> Result<()> {
        if self.config.no_llm {
            return Err(Error::Policy(
                "LUMEN_NO_LLM is set, so no model can be connected".into(),
            ));
        }
        Ok(())
    }

    pub async fn load_connections(self: &Arc<Self>) -> Result<()> {
        for saved in self.store.connections(LOCAL_WORKSPACE)? {
            let live = match self.key_of(&saved).await {
                Ok(key) => self.go_live(&saved, key.as_ref(), None).map(drop),
                Err(error) => Err(error),
            };
            if let Err(error) = live {
                tracing::warn!(connection = %saved.id, %error, "a saved connection cannot be used");
            }
        }
        Ok(())
    }

    pub async fn test_connection(self: &Arc<Self>, id: &str) -> Result<Connection> {
        self.models_allowed()?;
        let saved = self.saved_connection(id)?;
        let key = self.key_of(&saved).await?;
        let opened = self.opened(&saved, key.as_ref())?;
        let catalogue = self.catalogue();
        let listed = catalogue
            .as_ref()
            .and_then(|c| c.find(&opened.config.name, &opened.config.model));
        let found = opened.test(listed).await?;
        self.go_live(&saved, key.as_ref(), Some(&found))
    }

    pub async fn add_connection(
        self: &Arc<Self>,
        caller: &Caller,
        input: ConnectionInput,
    ) -> Result<Saved> {
        self.models_allowed()?;
        let ConnectionInput {
            provider,
            label,
            base_url,
            model,
            key,
        } = input;
        let texts = [
            Some(provider.as_str()),
            label.as_deref(),
            base_url.as_deref(),
            model.as_deref(),
        ];
        refuse_key_like(&texts)?;
        if let Some(key) = &key {
            refuse_key_in(key, &texts)?;
        }
        let (config, reach) =
            self.model_config(&provider, base_url.as_deref(), model.as_deref())?;
        if matches!(reach, Reach::ThisMachine) && *caller != Caller::Owner {
            return Err(Error::Forbidden(
                "only the owner at this computer may connect a model server that runs on it".into(),
            ));
        }
        let online = match reach {
            Reach::Configured => config.api_key_env.is_some() || !config.is_local(),
            Reach::ThisMachine => false,
            Reach::Only(_) => true,
        };
        if online && key.is_none() {
            return Err(Error::Invalid("an online provider needs a key".into()));
        }
        let opened = lumen_llm::Connection {
            id: String::new(),
            config: config.clone(),
            key: None,
            reach,
        };
        opened.check()?;
        let method = match key {
            Some(_) => ConnectionMethod::ApiKey,
            None => ConnectionMethod::Local,
        };
        let (secret_ref, notice) = self.keep_key(key).await?;
        let new = NewConnection {
            label: label.unwrap_or_else(|| provider.clone()),
            provider,
            method,
            base_url,
            secret_ref: secret_ref.clone(),
        };
        let made = self
            .store
            .create_connection(LOCAL_WORKSPACE, &new, &caller.principal())
            .and_then(|made| {
                self.store
                    .set_connection_model(LOCAL_WORKSPACE, &made.id, &config.model)
            });
        let made = match made {
            Ok(made) => made,
            Err(error) => {
                self.drop_key(secret_ref).await;
                return Err(error);
            }
        };
        let connection = self.test_connection(&made.id).await?;
        Ok(Saved { connection, notice })
    }

    pub async fn change_connection(
        self: &Arc<Self>,
        id: &str,
        change: ConnectionChange,
    ) -> Result<Saved> {
        let mut connection = self.saved_connection(id)?;
        let ConnectionChange { label, model, key } = change;
        let texts = [label.as_deref(), model.as_deref()];
        refuse_key_like(&texts)?;
        if let Ok(Some(old)) = self.key_of(&connection).await {
            refuse_key_in(&old, &texts)?;
        }
        let retest = key.is_some() || model.is_some();
        if retest {
            self.models_allowed()?;
        }
        if let Some(key) = &key {
            let saved = [
                Some(connection.provider.as_str()),
                connection.base_url.as_deref(),
            ];
            refuse_key_in(key, &texts)?;
            refuse_key_in(key, &saved)?;
        }
        if let Some(label) = label {
            connection = self.store.rename_connection(LOCAL_WORKSPACE, id, &label)?;
        }
        if !retest {
            return Ok(Saved {
                connection,
                notice: None,
            });
        }
        let model = model.or_else(|| connection.model().map(String::from));
        let (config, _) = self.model_config(
            &connection.provider,
            connection.base_url.as_deref(),
            model.as_deref(),
        )?;
        let (new_ref, notice) = self.keep_key(key).await?;
        if let Some(new_ref) = new_ref {
            let old = self
                .store
                .replace_connection_secret(LOCAL_WORKSPACE, id, Some(&new_ref))?;
            self.drop_key(old).await;
        }
        self.store
            .set_connection_model(LOCAL_WORKSPACE, id, &config.model)?;
        let connection = self.test_connection(id).await?;
        Ok(Saved { connection, notice })
    }

    pub async fn remove_connection(self: &Arc<Self>, id: &str) -> Result<Option<&'static str>> {
        let secret_ref = {
            let _alone = self
                .connecting
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let secret_ref = self.store.delete_connection(LOCAL_WORKSPACE, id)?;
            self.llm.disconnect(id);
            secret_ref
        };
        Ok(self.drop_key(secret_ref).await)
    }

    pub fn connection_problem(&self, saved: &Connection) -> Option<String> {
        if saved.status == ConnectionStatus::Unchecked {
            return None;
        }
        if !self.llm.has_connection(&saved.id) {
            return Some(NOT_LIVE.into());
        }
        serde_json::from_value::<ModelAbilities>(saved.capabilities.clone())
            .ok()?
            .problem
            .map(|problem| problem.to_string())
    }
}
