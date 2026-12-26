use std::path::Path;

use app_system_base::{Error, Result};
use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_foundation::{NSBundle, NSString};

pub(super) fn details(path: &Path) -> Result<(Option<String>, Option<String>)> {
    if !path.is_dir() {
        return Err(Error::invalid("expected an application bundle"));
    }
    autoreleasepool(|_| {
        let path_string = NSString::from_str(&path.to_string_lossy());
        let bundle = NSBundle::bundleWithPath(&path_string)
            .ok_or_else(|| Error::invalid("not an application bundle"))?;
        let field = |key: &str| {
            let key = NSString::from_str(key);
            let value: Option<Retained<AnyObject>> =
                unsafe { msg_send![&*bundle, objectForInfoDictionaryKey: &*key] };
            let value = value?.downcast::<NSString>().ok()?.to_string();
            (!value.trim().is_empty()).then_some(value)
        };
        let name = field("CFBundleDisplayName")
            .or_else(|| super::super::mac::shown_name(path))
            .or_else(|| field("CFBundleName"));
        let version = field("CFBundleShortVersionString").or_else(|| field("CFBundleVersion"));
        Ok((name, version))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finder_has_a_name_and_version() {
        let (name, version) =
            details(Path::new("/System/Library/CoreServices/Finder.app")).unwrap();
        assert!(name.is_some());
        assert!(version.is_some());
    }
}
