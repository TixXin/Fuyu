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

fn decode(bytes: Vec<u8>) -> Result<String> {
    String::from_utf8(bytes).map_err(|error| {
        let mut raw = error.into_bytes();
        raw.fill(0);
        Error::damaged("the stored secret is not text")
    })
}

fn refused_code(code: i32, doing: &str) -> Error {
    let message = format!("the keychain could not {doing}: OSStatus {code}");
    if [AUTH_FAILED, NO_PROMPT_ALLOWED, CANCELED].contains(&code) {
        Error::os_permission("keychain", message)
    } else {
        Error::failed(message)
    }
}

fn refused(error: Status, doing: &str) -> Error {
    refused_code(error.code(), doing)
}

impl Vault for System {
    fn room(&self) -> usize {
        usize::MAX
    }

    fn read(&self, service: &str, account: &str) -> Result<Option<String>> {
        match get_generic_password(service, account) {
            Ok(bytes) => decode(bytes).map(Some),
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

#[cfg(test)]
mod tests {
    use app_system_base::Code;

    use super::*;

    #[test]
    fn keychain_error_codes_map_without_looking_missing() {
        for code in [AUTH_FAILED, NO_PROMPT_ALLOWED, CANCELED] {
            let error = refused_code(code, "read");
            assert_eq!(error.code, Code::OsPermission);
            assert!(error.message.contains(&code.to_string()));
        }
        let other = refused_code(-50, "write");
        assert_eq!(other.code, Code::Failed);
        assert!(other.message.contains("-50"));
    }

    #[test]
    fn non_utf8_keychain_bytes_report_damage() {
        assert_eq!(decode(b"hello".to_vec()).unwrap(), "hello");
        assert_eq!(decode(vec![0xff, 0xfe]).unwrap_err().code, Code::Damaged);
    }
}
