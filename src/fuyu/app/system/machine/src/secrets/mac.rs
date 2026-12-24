use app_system_base::{Error, Result};
use security_framework::{
    base::Error as Status,
    passwords::{delete_generic_password, get_generic_password, set_generic_password},
};

use super::Vault;

const NOT_FOUND: i32 = -25300;
const AUTH_FAILED: i32 = -25293;
const NO_PROMPT_ALLOWED: i32 = -25308;
const CANCELED: i32 = -128;

pub struct System;

impl Vault for System {
    fn room(&self) -> usize {
        usize::MAX
    }

    fn read(&self, service: &str, account: &str) -> Result<Option<String>> {
        match get_generic_password(service, account) {
            Ok(bytes) => String::from_utf8(bytes)
                .map(Some)
                .map_err(|_| Error::damaged("the stored secret is not text")),
            Err(error) if error.code() == NOT_FOUND => Ok(None),
            Err(error) => Err(refused(error, "read")),
        }
    }

    fn write(&self, service: &str, account: &str, value: &str) -> Result<()> {
        set_generic_password(service, account, value.as_bytes())
            .map_err(|error| refused(error, "write"))
    }

    fn delete(&self, service: &str, account: &str) -> Result<()> {
        match delete_generic_password(service, account) {
            Ok(()) => Ok(()),
            Err(error) if error.code() == NOT_FOUND => Ok(()),
            Err(error) => Err(refused(error, "delete")),
        }
    }

    fn accounts(&self, _service: &str) -> Result<Option<Vec<String>>> {
        Ok(None)
    }
}

fn refused(error: Status, doing: &str) -> Error {
    let code = error.code();
    let message = format!("the keychain could not {doing}: OSStatus {code}");
    if [AUTH_FAILED, NO_PROMPT_ALLOWED, CANCELED].contains(&code) {
        Error::os_permission("keychain", message)
    } else {
        Error::failed(message)
    }
}
