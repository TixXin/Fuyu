use keyring::{Entry, Error as KeyringError};

use crate::user_error::{credential, UserError};

const CREDENTIAL_SERVICE: &str = "com.tixxin.fuyu.calendar";

fn entry(id: &str) -> Result<Entry, UserError> {
    Entry::new(&crate::dev_lane::service(CREDENTIAL_SERVICE), id).map_err(credential::open)
}

pub(crate) fn read(id: &str) -> Result<Option<String>, UserError> {
    match entry(id)?.get_password() {
        Ok(secret) => Ok(Some(secret)),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(error) => Err(credential::read(error)),
    }
}

pub(crate) fn save(id: &str, secret: &str) -> Result<(), UserError> {
    entry(id)?.set_password(secret).map_err(credential::save)
}

pub(crate) fn delete(id: &str) -> Result<(), UserError> {
    match entry(id)?.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(error) => Err(credential::delete(error)),
    }
}

pub(super) fn install() {
    crate::shell_hooks::install();
}
