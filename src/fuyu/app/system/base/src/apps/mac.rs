use std::ptr::{self, NonNull};

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::{CFArray, CFRetained, CFString, CFType, CFURL};
use objc2_foundation::{NSString, NSURL};

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn LSCopyApplicationURLsForBundleIdentifier(
        bundle_id: *const CFString,
        error: *mut *mut CFType,
    ) -> *mut CFArray;
}

fn text_of(url: &NSURL) -> Option<String> {
    let path = url.path()?.to_string();
    (!path.is_empty()).then_some(path)
}

pub fn path_of(app: &NSRunningApplication) -> Option<String> {
    let bundle = app.bundleURL().and_then(|url| text_of(&url));
    bundle.or_else(|| text_of(&*app.executableURL()?))
}

fn running_path(bundle_id: &str) -> Option<String> {
    let bundle_id = NSString::from_str(bundle_id);
    let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&bundle_id);
    let mut alive = running.iter().filter(|app| !app.isTerminated());
    alive.find_map(|app| path_of(&app))
}

fn installed_path(bundle_id: &str) -> Option<String> {
    let bundle_id = CFString::from_str(bundle_id);
    let found = unsafe { LSCopyApplicationURLsForBundleIdentifier(&*bundle_id, ptr::null_mut()) };
    let found = unsafe { CFRetained::from_raw(NonNull::new(found)?) };
    let found: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(found) };
    let best = found.iter().next()?;
    let url: *const CFURL = best.downcast_ref::<CFURL>()?;
    text_of(unsafe { &*url.cast::<NSURL>() })
}

pub fn path_for_bundle_id(bundle_id: &str) -> Option<String> {
    autoreleasepool(|_| running_path(bundle_id).or_else(|| installed_path(bundle_id)))
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    const FINDER: &str = "com.apple.finder";
    const FINDER_PATH: &str = "/System/Library/CoreServices/Finder.app";

    #[test]
    fn a_program_is_found_from_any_thread_whether_it_runs_or_not() {
        let looks: Vec<_> = (0..4)
            .map(|_| thread::spawn(|| (path_for_bundle_id(FINDER), installed_path(FINDER))))
            .collect();
        for look in looks {
            let (path, installed) = look.join().unwrap();
            assert_eq!(path.as_deref(), Some(FINDER_PATH));
            assert_eq!(installed.as_deref(), Some(FINDER_PATH));
        }
    }

    #[test]
    fn a_program_nobody_has_is_nowhere() {
        assert_eq!(path_for_bundle_id("com.example.not-installed-anywhere"), None);
        assert_eq!(path_for_bundle_id(""), None);
    }
}
