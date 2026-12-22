use crate::user_error::UserError;
use reqwest::Url;

const MAX_ORIGINS: usize = 24;

pub(super) fn read() -> Result<Vec<String>, UserError> {
    Ok(store::read()?.and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok()).unwrap_or_default())
}

fn write(origins: &[String]) -> Result<(), UserError> {
    if origins.is_empty() {
        return store::write(None);
    }
    let text = serde_json::to_string(origins).map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?;
    store::write(Some(&text))
}

pub(super) fn approve(origin: &str) -> Result<(), UserError> {
    let mut origins = read()?;
    if origins.iter().any(|known| known == origin) {
        return Ok(());
    }
    origins.push(origin.to_owned());
    let start = origins.len().saturating_sub(MAX_ORIGINS);
    write(&origins[start..])
}

pub(super) fn origin_of(address: &str) -> Option<String> {
    Url::parse(address.trim()).ok().map(|url| url.origin().ascii_serialization()).filter(|origin| origin != "null")
}

pub(super) fn reset_to(address: Option<&str>) -> Result<(), UserError> {
    let origins: Vec<String> = address.and_then(origin_of).into_iter().collect();
    write(&origins)
}

#[cfg(not(test))]
mod store {
    use crate::user_error::{credential, UserError};
    use keyring::{Entry, Error as KeyringError};

    const ACCOUNT: &str = "custom-key-origins";

    fn entry() -> Result<Entry, UserError> {
        Entry::new(&crate::dev_lane::service("com.tixxin.fuyu.translation"), ACCOUNT).map_err(credential::open)
    }

    pub(super) fn read() -> Result<Option<String>, UserError> {
        match entry()?.get_password() {
            Ok(text) => Ok(Some(text)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(credential::read(error)),
        }
    }

    pub(super) fn write(text: Option<&str>) -> Result<(), UserError> {
        let entry = entry()?;
        match text {
            Some(text) => entry.set_password(text).map_err(credential::save),
            None => match entry.delete_credential() {
                Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
                Err(error) => Err(credential::delete(error)),
            },
        }
    }
}

#[cfg(test)]
mod store {
    use crate::user_error::UserError;
    use std::sync::{Mutex, PoisonError};

    static STORED: Mutex<Option<String>> = Mutex::new(None);

    pub(super) fn read() -> Result<Option<String>, UserError> {
        Ok(STORED.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }

    pub(super) fn write(text: Option<&str>) -> Result<(), UserError> {
        *STORED.lock().unwrap_or_else(PoisonError::into_inner) = text.map(str::to_owned);
        Ok(())
    }
}
