use std::sync::Arc;

use lumen_core::{Error, Result};
use lumen_llm::signin::openai::{Failure, SignIn, Tokens};
use lumen_store::SecretRef;
use tokio::sync::Mutex;
use zeroize::Zeroizing;

use crate::secrets::{Secret, SecretPlace, Secrets};

pub fn keep(secrets: &Secrets, held: &Tokens) -> Result<(SecretRef, SecretPlace)> {
    secrets.keep_sign_in(&Secret::new(held.to_keep().as_str())?)
}

pub fn kept(secrets: &Secrets, name: &SecretRef) -> Result<Option<Tokens>> {
    let Some(secret) = secrets.read(name)? else {
        return Ok(None);
    };
    Tokens::from_kept(secret.expose())
        .map(Some)
        .ok_or_else(|| Error::Storage("the kept sign-in is damaged".into()))
}

#[derive(Default)]
enum Held {
    #[default]
    Unread,
    SignedIn(Tokens),
    SignedOut,
}

pub struct PlanSignIn {
    sign_in: SignIn,
    secrets: Arc<Secrets>,
    name: SecretRef,
    held: Mutex<Held>,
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
        if let Held::Unread = *turn
            && let Some(read) = kept(&self.secrets, &self.name)?
        {
            *turn = Held::SignedIn(read);
        }
        let Held::SignedIn(held) = &mut *turn else {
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
        let read;
        let revoked = match &*turn {
            Held::SignedOut => return Ok(Ok(())),
            Held::SignedIn(held) => self.sign_in.sign_out(held).await,
            Held::Unread => {
                read = kept(&self.secrets, &self.name);
                match &read {
                    Ok(Some(held)) => self.sign_in.sign_out(held).await,
                    Ok(None) => Ok(()),
                    Err(_) => Err(Failure::NotRevoked),
                }
            }
        };
        self.secrets.remove(&self.name)?;
        *turn = Held::SignedOut;
        Ok(revoked)
    }
}
