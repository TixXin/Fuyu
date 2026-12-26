use app_system_base::{Error, Result};
use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_foundation::{NSArray, NSBundle, NSString, NSURL};

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn LSRegisterURL(url: *const NSURL, update: u8) -> i32;
}

fn declared(bundle: &NSBundle, group: &str, key: &str, wanted: &str) -> bool {
    let group = NSString::from_str(group);
    let key = NSString::from_str(key);
    let entries: Option<Retained<NSArray<AnyObject>>> =
        unsafe { msg_send![bundle, objectForInfoDictionaryKey: &*group] };
    let Some(entries) = entries else { return false };
    entries.to_vec().iter().any(|entry| {
        let items: Option<Retained<NSArray<NSString>>> =
            unsafe { msg_send![&**entry, objectForKey: &*key] };
        items.is_some_and(|items| {
            items
                .to_vec()
                .iter()
                .any(|item| item.to_string().eq_ignore_ascii_case(wanted))
        })
    })
}

pub(super) fn register(types: &[String]) -> Result<()> {
    autoreleasepool(|_| {
        let bundle = NSBundle::mainBundle();
        let supported = if types.is_empty() {
            declared(&bundle, "CFBundleURLTypes", "CFBundleURLSchemes", "fuyu")
        } else {
            types.iter().all(|ext| {
                declared(
                    &bundle,
                    "CFBundleDocumentTypes",
                    "CFBundleTypeExtensions",
                    &ext[1..],
                )
            })
        };
        if !supported {
            return Err(Error::unsupported(
                "the app bundle does not declare this type",
            ));
        }
        let url = bundle.bundleURL();
        let status = unsafe { LSRegisterURL(&*url, 1) };
        if status != 0 {
            return Err(Error::failed(format!("Launch Services returned {status}")));
        }
        Ok(())
    })
}
