use std::collections::BTreeSet;

use fuyu_contracts_ai::codes;
use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_machine::secrets::{Get, List, Remove, Secrets, Set};
use fuyu_system_net::net::SecretHeader;

use crate::address::Address;
use crate::providers::{CUSTOM, Provider};
use crate::trouble::{KEY, KEY_STORE, Trouble};

const ORIGINS: &str = "custom-key-origins";
const MAX_KEY: usize = 2_000;

fn typed(text: &str) -> Option<&str> {
    let key = text.trim();
    let fits = !key.is_empty() && key.len() <= MAX_KEY && key.bytes().all(|byte| byte.is_ascii_graphic());
    fits.then_some(key)
}

async fn read(secrets: &dyn Secrets, name: &str) -> Result<Option<String>, Trouble> {
    match secrets.get(Caller::default(), Get { name: name.to_owned(), plugin: None }).await {
        Ok(secret) => Ok(Some(secret.value.trim().to_owned()).filter(|value| !value.is_empty())),
        Err(failure) if failure.is(Failure::NOT_FOUND) => Ok(None),
        Err(_) => Err(Trouble::new(KEY_STORE)),
    }
}

async fn write(secrets: &dyn Secrets, name: &str, value: &str) -> Result<(), Trouble> {
    let set = Set { name: name.to_owned(), value: value.to_owned() };
    secrets.set(Caller::default(), set).await.map_err(|_| Trouble::new(KEY_STORE))
}

async fn forget(secrets: &dyn Secrets, name: &str) -> Result<(), Trouble> {
    secrets.remove(Caller::default(), Remove { name: name.to_owned() }).await.map_err(|_| Trouble::new(KEY_STORE))
}

pub async fn names(secrets: &dyn Secrets) -> Result<BTreeSet<String>, Trouble> {
    let names = secrets.list(Caller::default(), List::default()).await.map_err(|_| Trouble::new(KEY_STORE))?;
    Ok(names.names.into_iter().collect())
}

pub async fn save(secrets: &dyn Secrets, provider: &str, text: &str, custom_address: &str) -> Result<(), Trouble> {
    let key = typed(text).ok_or(Trouble::new(KEY))?;
    if provider == CUSTOM {
        forget(secrets, CUSTOM).await?;
        match Address::custom(custom_address) {
            Ok(address) => approve(secrets, &address.origin).await?,
            Err(_) => forget(secrets, ORIGINS).await?,
        }
    }
    write(secrets, provider, key).await
}

pub async fn remove(secrets: &dyn Secrets, provider: &str) -> Result<(), Trouble> {
    forget(secrets, provider).await?;
    if provider == CUSTOM {
        forget(secrets, ORIGINS).await?;
    }
    Ok(())
}

async fn approve(secrets: &dyn Secrets, origin: &str) -> Result<(), Trouble> {
    let origins = serde_json::to_string(&[origin]).unwrap_or_default();
    write(secrets, ORIGINS, &origins).await
}

pub async fn for_address(secrets: &dyn Secrets, provider: &Provider, address: &Address) -> Result<Option<SecretHeader>, Trouble> {
    if !names(secrets).await?.contains(provider.id) {
        let keyless = provider.is_custom() && address.local;
        return if keyless { Ok(None) } else { Err(Trouble::new(codes::NO_KEY)) };
    }
    if provider.is_custom() {
        match read(secrets, ORIGINS).await? {
            None => approve(secrets, &address.origin).await?,
            Some(list) => {
                let approved: Vec<String> = serde_json::from_str(&list).unwrap_or_default();
                if !address.local && !approved.contains(&address.origin) {
                    return Err(Trouble { origin: address.origin.clone(), ..Trouble::new(codes::KEY_ADDRESS_CHANGED) });
                }
            }
        }
    }
    Ok(Some(SecretHeader {
        name: "authorization".to_owned(),
        secret: provider.id.to_owned(),
        host: address.pinned.clone(),
        prefix: "Bearer ".to_owned(),
    }))
}

pub async fn clean(secrets: &dyn Secrets, sent: Option<&SecretHeader>, trouble: Trouble) -> Trouble {
    if trouble.raw.is_empty() {
        return trouble;
    }
    let Some(sent) = sent else { return trouble.told(None) };
    match read(secrets, &sent.secret).await {
        Ok(key) => trouble.told(key.as_deref()),
        Err(_) => trouble.untold(),
    }
}
