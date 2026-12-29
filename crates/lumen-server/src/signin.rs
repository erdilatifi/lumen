use lumen_core::{Error, Result};
use lumen_llm::signin::openai::{Failure, SignIn, Tokens};
use lumen_store::SecretRef;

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

pub async fn renew(
    sign_in: &SignIn,
    secrets: &Secrets,
    name: &SecretRef,
    now: u64,
) -> Result<std::result::Result<(Tokens, SecretRef), Failure>> {
    let Some(mut held) = kept(secrets, name)? else {
        return Ok(Err(Failure::Expired));
    };
    if let Err(failure) = sign_in.renew(&mut held, now).await {
        return Ok(Err(failure));
    }
    let (renewed, _) = keep(secrets, &held)?;
    secrets.remove(name)?;
    Ok(Ok((held, renewed)))
}

pub async fn sign_out(
    sign_in: &SignIn,
    secrets: &Secrets,
    name: &SecretRef,
) -> Result<std::result::Result<(), Failure>> {
    let Some(held) = kept(secrets, name)? else {
        return Ok(Ok(()));
    };
    let revoked = sign_in.sign_out(&held).await;
    secrets.remove(name)?;
    Ok(revoked)
}
