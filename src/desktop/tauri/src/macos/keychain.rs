use std::{
    ffi::{c_char, c_void, CString},
    fmt,
};

type CFTypeRef = *const c_void;
type CFIndex = isize;

const UTF8: u32 = 0x0800_0100;
const ERR_SEC_SUCCESS: i32 = 0;
const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: CFTypeRef;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFStringCreateWithCString(allocator: CFTypeRef, text: *const c_char, encoding: u32) -> CFTypeRef;
    fn CFDictionaryCreate(
        allocator: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        num_values: CFIndex,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFTypeRef;
    fn CFRelease(value: CFTypeRef);
}

#[link(name = "Security", kind = "framework")]
extern "C" {
    static kSecClass: CFTypeRef;
    static kSecClassGenericPassword: CFTypeRef;
    static kSecAttrService: CFTypeRef;
    static kSecAttrAccount: CFTypeRef;
    static kSecReturnAttributes: CFTypeRef;
    static kSecMatchLimit: CFTypeRef;
    static kSecMatchLimitOne: CFTypeRef;
    fn SecItemCopyMatching(query: CFTypeRef, result: *mut CFTypeRef) -> i32;
}

struct Owned(CFTypeRef);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn cf_string(text: &str) -> Option<Owned> {
    let text = CString::new(text).ok()?;
    let value = unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), UTF8) };
    (!value.is_null()).then_some(Owned(value))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeychainStatus(pub(crate) i32);

impl fmt::Debug for KeychainStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("KeychainStatus").field("code", &self.0).finish()
    }
}

impl fmt::Display for KeychainStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Keychain OSStatus {}", self.0)
    }
}

pub(crate) fn generic_password_exists(service: &str, account: &str) -> Result<bool, KeychainStatus> {
    if service.is_empty() || account.is_empty() {
        return Ok(false);
    }
    let Some(service_cf) = cf_string(service) else {
        return Ok(false);
    };
    let Some(account_cf) = cf_string(account) else {
        return Ok(false);
    };
    let keys = unsafe {
        [
            kSecClass,
            kSecAttrService,
            kSecAttrAccount,
            kSecReturnAttributes,
            kSecMatchLimit,
        ]
    };
    let values = unsafe {
        [
            kSecClassGenericPassword,
            service_cf.0,
            account_cf.0,
            kCFBooleanTrue,
            kSecMatchLimitOne,
        ]
    };
    let query = unsafe {
        CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            keys.len() as CFIndex,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        )
    };
    if query.is_null() {
        return Ok(false);
    }
    let query = Owned(query);
    let mut found: CFTypeRef = std::ptr::null();
    let status = unsafe { SecItemCopyMatching(query.0, &mut found) };
    let _found = (!found.is_null()).then_some(Owned(found));
    match status {
        ERR_SEC_SUCCESS => Ok(true),
        ERR_SEC_ITEM_NOT_FOUND => Ok(false),
        other => Err(KeychainStatus(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_or_missing_generic_passwords_report_false_without_error() {
        assert_eq!(generic_password_exists("", "account"), Ok(false));
        assert_eq!(generic_password_exists("service", ""), Ok(false));
        assert_eq!(
            generic_password_exists("com.tixxin.fuyu.nonexistent.test.service", "missing-account"),
            Ok(false)
        );
    }

    #[test]
    fn status_debug_format_exposes_code_for_stale_app_detection() {
        let status = KeychainStatus(-67_068);
        assert!(format!("{status:?}").contains("code: -67068"));
        assert_eq!(format!("{status}"), "Keychain OSStatus -67068");
    }
}
