use std::sync::Arc;

use lumen_core::{Error, Result};
use lumen_llm::signin::openai::{Failure, SignIn, Tokens};
use lumen_store::SecretRef;
use tokio::sync::Mutex;
use zeroize::Zeroizing;

use crate::secrets::{Secret, SecretPlace, Secrets};

pub fn keep(secrets: &Secrets, held: &Tokens) -> Result<(SecretRef, SecretPlace)> {
    secrets.keep(&Secret::new(held.to_keep().as_str())?)
}

pub fn kept(secrets: &Secrets, name: &SecretRef) -> Result<Option<Tokens>> {
    let Some(secret) = secrets.read(name)? else {
        return Ok(None);
    };
    Tokens::from_kept(secret.expose())
        .map(Some)
        .ok_or_else(|| Error::Storage("the kept sign-in is damaged".into()))
}

pub struct PlanSignIn {
    sign_in: SignIn,
    secrets: Arc<Secrets>,
    name: SecretRef,
    held: Mutex<Option<Tokens>>,
}

impl PlanSignIn {
    pub fn new(sign_in: SignIn, secrets: Arc<Secrets>, name: SecretRef) -> Arc<Self> {
        Arc::new(Self {
            sign_in,
            secrets,
            name,
            held: Mutex::default(),
        })
    }

    pub async fn access(
        self: &Arc<Self>,
        now: u64,
    ) -> Result<std::result::Result<Zeroizing<String>, Failure>> {
        let this = self.clone();
        tokio::spawn(async move { this.renewed(now).await })
            .await
            .map_err(|e| Error::Storage(format!("the sign-in was not renewed: {e}")))?
    }

    async fn renewed(&self, now: u64) -> Result<std::result::Result<Zeroizing<String>, Failure>> {
        let mut turn = self.held.lock().await;
        if turn.is_none() {
            *turn = kept(&self.secrets, &self.name)?;
        }
        let Some(held) = turn.as_mut() else {
            return Ok(Err(Failure::Expired));
        };
        let before = held.refresh.clone();
        if let Err(failure) = self.sign_in.renew(held, now).await {
            return Ok(Err(failure));
        }
        if held.refresh != before {
            let entry = Secret::new(held.to_keep().as_str())?;
            self.secrets.replace(&self.name, &entry)?;
        }
        Ok(Ok(held.access.clone()))
    }

    pub async fn sign_out(&self) -> Result<std::result::Result<(), Failure>> {
        let mut turn = self.held.lock().await;
        let revoked = match turn
            .take()
            .map_or_else(|| kept(&self.secrets, &self.name), |held| Ok(Some(held)))
        {
            Ok(Some(held)) => self.sign_in.sign_out(&held).await,
            Ok(None) => Ok(()),
            Err(_) => Err(Failure::NotRevoked),
        };
        self.secrets.remove(&self.name)?;
        Ok(revoked)
    }
}
