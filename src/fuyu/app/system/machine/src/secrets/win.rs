use app_system_base::{Error, Result};
use windows::{
    Win32::{
        Foundation::ERROR_NOT_FOUND,
        Security::Credentials::{
            CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_ENTERPRISE, CRED_TYPE_GENERIC, CREDENTIALW,
            CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

use super::Vault;

pub struct System;

struct Freed(*const core::ffi::c_void);

impl Drop for Freed {
    fn drop(&mut self) {
        unsafe { CredFree(self.0) };
    }
}

impl Vault for System {
    fn room(&self) -> usize {
        CRED_MAX_CREDENTIAL_BLOB_SIZE as usize
    }

    fn read(&self, service: &str, account: &str) -> Result<Option<String>> {
        let target = HSTRING::from(target(service, account));
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        let read = unsafe { CredReadW(&target, CRED_TYPE_GENERIC, None, &mut found) };
        if let Err(error) = read {
            return absent(error, "read").map(|()| None);
        }
        let _freed = Freed(found.cast());
        let blob = unsafe { blob(found) };
        let text = decode(blob);
        blob.fill(0);
        text.map(Some)
    }

    fn write(&self, service: &str, account: &str, value: &str) -> Result<()> {
        let mut target = wide(&target(service, account));
        let mut user = wide(account);
        let mut blob = encode(value);
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            UserName: PWSTR(user.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_ENTERPRISE,
            ..Default::default()
        };
        let written = unsafe { CredWriteW(&credential, 0) };
        blob.fill(0);
        written.map_err(|error| refused(error, "write"))
    }

    fn delete(&self, service: &str, account: &str) -> Result<()> {
        let target = HSTRING::from(target(service, account));
        match unsafe { CredDeleteW(&target, CRED_TYPE_GENERIC, None) } {
            Ok(()) => Ok(()),
            Err(error) => absent(error, "delete"),
        }
    }

    fn accounts(&self, service: &str) -> Result<Option<Vec<String>>> {
        let mut count = 0;
        let mut list: *mut *mut CREDENTIALW = std::ptr::null_mut();
        if let Err(error) = unsafe { CredEnumerateW(PCWSTR::null(), None, &mut count, &mut list) } {
            return absent(error, "list").map(|()| Some(Vec::new()));
        }
        let _freed = Freed(list.cast_const().cast());
        let items = unsafe { std::slice::from_raw_parts(list, count as usize) };
        let mut accounts = Vec::new();
        for &item in items {
            unsafe { blob(item) }.fill(0);
            let credential = unsafe { &*item };
            if credential.Type != CRED_TYPE_GENERIC
                || credential.TargetName.is_null()
                || credential.UserName.is_null()
            {
                continue;
            }
            let (Ok(named), Ok(user)) = (unsafe {
                (
                    credential.TargetName.to_string(),
                    credential.UserName.to_string(),
                )
            }) else {
                continue;
            };
            if is_ours(&named, &user, service) {
                accounts.push(user);
            }
        }
        Ok(Some(accounts))
    }
}

unsafe fn blob<'a>(credential: *mut CREDENTIALW) -> &'a mut [u8] {
    let credential = unsafe { &*credential };
    if credential.CredentialBlob.is_null() {
        return &mut [];
    }
    unsafe {
        std::slice::from_raw_parts_mut(
            credential.CredentialBlob,
            credential.CredentialBlobSize as usize,
        )
    }
}

fn target(service: &str, account: &str) -> String {
    format!("{account}.{service}")
}

fn is_ours(named: &str, user: &str, service: &str) -> bool {
    named.eq_ignore_ascii_case(&target(service, user))
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn encode(value: &str) -> Vec<u8> {
    value.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn decode(blob: &[u8]) -> Result<String> {
    let damaged = || Error::damaged("the stored secret is not text");
    let (pairs, rest) = blob.as_chunks::<2>();
    if !rest.is_empty() {
        return Err(damaged());
    }
    char::decode_utf16(pairs.iter().map(|pair| u16::from_le_bytes(*pair)))
        .collect::<std::result::Result<String, _>>()
        .map_err(|_| damaged())
}

fn absent(error: windows::core::Error, doing: &str) -> Result<()> {
    if error.code() == ERROR_NOT_FOUND.to_hresult() {
        Ok(())
    } else {
        Err(refused(error, doing))
    }
}

fn refused(error: windows::core::Error, doing: &str) -> Error {
    let code = error.code().0;
    Error::failed(format!(
        "the credential store could not {doing}: {} ({code:#010x})",
        error.message()
    ))
}

#[cfg(test)]
#[path = "../../../../tests/desktop/win.rs"]
mod desktop;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_named_and_encoded_as_the_old_app_did() {
        let service = "com.tixxin.fuyu.plugin.@fuyu/image-host";
        assert_eq!(
            target(service, "access-key"),
            "access-key.com.tixxin.fuyu.plugin.@fuyu/image-host"
        );
        assert!(is_ours(&target(service, "k"), "k", service));
        assert!(!is_ours(&target(service, "k"), "other", service));
        assert!(!is_ours("k.com.tixxin.fuyu.translation", "k", service));
        assert_eq!(encode("a字"), [b'a', 0, 0x57, 0x5b]);
        assert_eq!(decode(&encode("a字😀")).unwrap(), "a字😀");
    }

    #[test]
    fn bytes_that_are_not_text_are_damaged_not_missing() {
        for blob in [&[1u8][..], &[0x00, 0xd8]] {
            let code = decode(blob).unwrap_err().code;
            assert_eq!(code, app_system_base::Code::Damaged);
        }
    }

    #[test]
    fn an_entry_that_was_never_written_reads_as_nothing() {
        use windows::Win32::Foundation::ERROR_NO_SUCH_LOGON_SESSION;
        use windows::core::Error as WinError;

        let missing = WinError::from_hresult(ERROR_NOT_FOUND.to_hresult());
        assert_eq!(absent(missing, "read"), Ok(()));
        let unavailable = WinError::from_hresult(ERROR_NO_SUCH_LOGON_SESSION.to_hresult());
        let failure = absent(unavailable, "read").unwrap_err();
        assert_eq!(failure.code, app_system_base::Code::Failed);

        let service = format!("fuyu-test-never-written-{}", std::process::id());
        let read = System.read(&service, "absent");
        if read.as_ref().err() == Some(&failure) && !desktop::available("在登录会话中读取不存在的条目") {
            return;
        }
        assert!(read.unwrap().is_none());
    }
}
