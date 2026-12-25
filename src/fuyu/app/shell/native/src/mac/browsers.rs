use std::{collections::HashSet, sync::OnceLock};

use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject},
    sel,
};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSArray, NSString};

use crate::rules::mac::{is_mac_browser, registered_entries};

fn handlers_for(probe: &str) -> Vec<String> {
    let Some(url_class) = AnyClass::get(c"NSURL") else { return Vec::new() };
    let text = NSString::from_str(probe);
    let url: Option<Retained<AnyObject>> = unsafe { msg_send![url_class, URLWithString: &*text] };
    let Some(url) = url else { return Vec::new() };
    let workspace = NSWorkspace::sharedWorkspace();
    let supported: bool = unsafe { msg_send![&*workspace, respondsToSelector: sel!(URLsForApplicationsToOpenURL:)] };
    if !supported {
        return Vec::new();
    }
    let apps: Option<Retained<NSArray<AnyObject>>> = unsafe { msg_send![&*workspace, URLsForApplicationsToOpenURL: &*url] };
    let Some(apps) = apps else { return Vec::new() };
    apps.iter()
        .filter_map(|app| {
            let path: Option<Retained<NSString>> = unsafe { msg_send![&*app, path] };
            path.map(|path| path.to_string())
        })
        .collect()
}

fn installed() -> HashSet<String> {
    ["https://example.com", "http://example.com"]
        .into_iter()
        .flat_map(handlers_for)
        .flat_map(|path| registered_entries(&path))
        .collect()
}

pub(super) fn is_browser(path: &str) -> bool {
    static INSTALLED: OnceLock<HashSet<String>> = OnceLock::new();
    is_mac_browser(path, INSTALLED.get_or_init(installed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a live macOS session with the user present"]
    fn the_browsers_of_this_computer_are_recognized() {
        for entry in installed() {
            assert!(!entry.is_empty() && !entry.contains('/'), "{entry}");
        }
        assert!(is_browser("/Applications/Safari.app/Contents/MacOS/Safari"));
    }
}
