use objc2_core_foundation::{CFArray, CFDictionary, CFRetained, CFString, CFType};
use std::{
    collections::BTreeSet,
    ffi::{c_char, c_void, CString},
    fmt,
    ptr::NonNull,
    sync::{Mutex, PoisonError},
};

type CFTypeRef = *const c_void;
type CFIndex = isize;

const UTF8: u32 = 0x0800_0100;
const ERR_SEC_SUCCESS: i32 = 0;
const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;
const ERR_SEC_AUTH_FAILED: i32 = -25293;
const ERR_SEC_INTERACTION_NOT_ALLOWED: i32 = -25308;
const ERR_SEC_USER_CANCELED: i32 = -128;
const ERR_SEC_ALLOCATE: i32 = -108;

static INTERACTION: Mutex<()> = Mutex::new(());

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
    static kSecAttrLabel: CFTypeRef;
    static kSecReturnAttributes: CFTypeRef;
    static kSecReturnData: CFTypeRef;
    static kSecMatchLimit: CFTypeRef;
    static kSecMatchLimitOne: CFTypeRef;
    static kSecMatchLimitAll: CFTypeRef;
    fn SecItemCopyMatching(query: CFTypeRef, result: *mut CFTypeRef) -> i32;
    fn SecItemUpdate(query: CFTypeRef, attributes: CFTypeRef) -> i32;
    fn SecKeychainGetUserInteractionAllowed(state: *mut u8) -> i32;
    fn SecKeychainSetUserInteractionAllowed(state: u8) -> i32;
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

fn dictionary(pairs: &[(CFTypeRef, CFTypeRef)]) -> Option<Owned> {
    let keys: Vec<CFTypeRef> = pairs.iter().map(|(key, _)| *key).collect();
    let values: Vec<CFTypeRef> = pairs.iter().map(|(_, value)| *value).collect();
    let created = unsafe {
        CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            keys.len() as CFIndex,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        )
    };
    (!created.is_null()).then_some(Owned(created))
}

fn copy_matching(pairs: &[(CFTypeRef, CFTypeRef)]) -> (i32, Option<CFRetained<CFType>>) {
    let Some(query) = dictionary(pairs) else {
        return (ERR_SEC_ALLOCATE, None);
    };
    let mut found: CFTypeRef = std::ptr::null();
    let status = unsafe { SecItemCopyMatching(query.0, &mut found) };
    let found = NonNull::new(found.cast_mut()).map(|raw| unsafe { CFRetained::from_raw(raw.cast::<CFType>()) });
    (status, found)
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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct GenericPassword {
    pub(crate) service: String,
    pub(crate) account: String,
    pub(crate) label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    Allowed,
    NeedsApproval,
    Missing,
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
    let (status, _found) = unsafe {
        copy_matching(&[
            (kSecClass, kSecClassGenericPassword),
            (kSecAttrService, service_cf.0),
            (kSecAttrAccount, account_cf.0),
            (kSecReturnAttributes, kCFBooleanTrue),
            (kSecMatchLimit, kSecMatchLimitOne),
        ])
    };
    match status {
        ERR_SEC_SUCCESS => Ok(true),
        ERR_SEC_ITEM_NOT_FOUND => Ok(false),
        other => Err(KeychainStatus(other)),
    }
}

fn attribute(item: &CFDictionary<CFString, CFType>, key: CFTypeRef) -> Option<String> {
    let key = unsafe { &*key.cast::<CFString>() };
    Some(item.get(key)?.downcast_ref::<CFString>()?.to_string())
}

pub(crate) fn generic_passwords(wanted: impl Fn(&str) -> bool) -> Result<Vec<GenericPassword>, KeychainStatus> {
    let (status, found) = unsafe {
        copy_matching(&[
            (kSecClass, kSecClassGenericPassword),
            (kSecReturnAttributes, kCFBooleanTrue),
            (kSecMatchLimit, kSecMatchLimitAll),
        ])
    };
    match status {
        ERR_SEC_SUCCESS => {}
        ERR_SEC_ITEM_NOT_FOUND => return Ok(Vec::new()),
        other => return Err(KeychainStatus(other)),
    }
    let Some(list) = found.and_then(|found| found.downcast::<CFArray>().ok()) else {
        return Ok(Vec::new());
    };
    let list: &CFArray<CFType> = unsafe { list.cast_unchecked() };
    let mut items = BTreeSet::new();
    for entry in list.iter() {
        let Some(item) = entry.downcast_ref::<CFDictionary>() else {
            continue;
        };
        let item: &CFDictionary<CFString, CFType> = unsafe { item.cast_unchecked() };
        let (Some(service), Some(account)) = (attribute(item, unsafe { kSecAttrService }), attribute(item, unsafe { kSecAttrAccount })) else {
            continue;
        };
        if wanted(&service) {
            let label = attribute(item, unsafe { kSecAttrLabel }).unwrap_or_default();
            items.insert(GenericPassword { service, account, label });
        }
    }
    Ok(items.into_iter().collect())
}

fn read_status(item: &GenericPassword) -> i32 {
    let (Some(service_cf), Some(account_cf)) = (cf_string(&item.service), cf_string(&item.account)) else {
        return ERR_SEC_ITEM_NOT_FOUND;
    };
    let (status, _data) = unsafe {
        copy_matching(&[
            (kSecClass, kSecClassGenericPassword),
            (kSecAttrService, service_cf.0),
            (kSecAttrAccount, account_cf.0),
            (kSecReturnData, kCFBooleanTrue),
            (kSecMatchLimit, kSecMatchLimitOne),
        ])
    };
    status
}

fn access_from_status(status: i32) -> Result<Access, KeychainStatus> {
    match status {
        ERR_SEC_SUCCESS => Ok(Access::Allowed),
        ERR_SEC_ITEM_NOT_FOUND => Ok(Access::Missing),
        ERR_SEC_AUTH_FAILED | ERR_SEC_INTERACTION_NOT_ALLOWED | ERR_SEC_USER_CANCELED => Ok(Access::NeedsApproval),
        other => Err(KeychainStatus(other)),
    }
}

struct WithoutPrompts(u8);

impl WithoutPrompts {
    fn start() -> Self {
        let mut before = 1u8;
        unsafe {
            SecKeychainGetUserInteractionAllowed(&mut before);
            SecKeychainSetUserInteractionAllowed(0);
        }
        Self(before)
    }
}

impl Drop for WithoutPrompts {
    fn drop(&mut self) {
        unsafe { SecKeychainSetUserInteractionAllowed(self.0) };
    }
}

pub(crate) fn access_without_prompts(items: &[GenericPassword]) -> Vec<Result<Access, KeychainStatus>> {
    let _guard = INTERACTION.lock().unwrap_or_else(PoisonError::into_inner);
    let _quiet = WithoutPrompts::start();
    items.iter().map(|item| access_from_status(read_status(item))).collect()
}

pub(crate) fn ask_for_access(item: &GenericPassword) -> Result<Access, KeychainStatus> {
    let _guard = INTERACTION.lock().unwrap_or_else(PoisonError::into_inner);
    match read_status(item) {
        ERR_SEC_USER_CANCELED => Err(KeychainStatus(ERR_SEC_USER_CANCELED)),
        status => access_from_status(status),
    }
}

fn update_label(item: &GenericPassword, label: &str) -> Result<(), KeychainStatus> {
    let (Some(service_cf), Some(account_cf), Some(label_cf)) = (cf_string(&item.service), cf_string(&item.account), cf_string(label)) else {
        return Err(KeychainStatus(ERR_SEC_ALLOCATE));
    };
    let query = unsafe { dictionary(&[(kSecClass, kSecClassGenericPassword), (kSecAttrService, service_cf.0), (kSecAttrAccount, account_cf.0)]) };
    let attributes = unsafe { dictionary(&[(kSecAttrLabel, label_cf.0)]) };
    let (Some(query), Some(attributes)) = (query, attributes) else {
        return Err(KeychainStatus(ERR_SEC_ALLOCATE));
    };
    match unsafe { SecItemUpdate(query.0, attributes.0) } {
        ERR_SEC_SUCCESS => Ok(()),
        other => Err(KeychainStatus(other)),
    }
}

pub(crate) fn relabel_without_prompts(changes: &[(GenericPassword, String)]) -> Vec<Result<bool, KeychainStatus>> {
    let _guard = INTERACTION.lock().unwrap_or_else(PoisonError::into_inner);
    let _quiet = WithoutPrompts::start();
    changes
        .iter()
        .map(|(item, label)| {
            if access_from_status(read_status(item))? != Access::Allowed {
                return Ok(false);
            }
            update_label(item, label).map(|()| true)
        })
        .collect()
}

pub(crate) fn is_user_cancel(status: KeychainStatus) -> bool {
    status.0 == ERR_SEC_USER_CANCELED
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
    fn denied_or_locked_reads_count_as_needing_approval() {
        for status in [ERR_SEC_AUTH_FAILED, ERR_SEC_INTERACTION_NOT_ALLOWED, ERR_SEC_USER_CANCELED] {
            assert_eq!(access_from_status(status), Ok(Access::NeedsApproval));
        }
        assert_eq!(access_from_status(ERR_SEC_SUCCESS), Ok(Access::Allowed));
        assert_eq!(access_from_status(ERR_SEC_ITEM_NOT_FOUND), Ok(Access::Missing));
        assert_eq!(access_from_status(-50), Err(KeychainStatus(-50)));
        assert!(is_user_cancel(KeychainStatus(ERR_SEC_USER_CANCELED)));
    }

    #[test]
    fn missing_items_are_listed_and_probed_without_prompts() {
        let wanted = "com.tixxin.fuyu.nonexistent.test.service";
        assert_eq!(generic_passwords(|service| service == wanted), Ok(Vec::new()));
        let missing = GenericPassword { service: wanted.into(), account: "missing-account".into(), label: String::new() };
        assert_eq!(access_without_prompts(std::slice::from_ref(&missing)), vec![Ok(Access::Missing)]);
        assert_eq!(relabel_without_prompts(&[(missing, "Fuyu".into())]), vec![Ok(false)]);
    }

    #[test]
    fn status_debug_format_exposes_code_for_stale_app_detection() {
        let status = KeychainStatus(-67_068);
        assert!(format!("{status:?}").contains("code: -67068"));
        assert_eq!(format!("{status}"), "Keychain OSStatus -67068");
    }
}
