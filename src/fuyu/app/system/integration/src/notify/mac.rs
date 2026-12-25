use std::{ptr::NonNull, time::Duration};

use app_system_base::{
    Result,
    main_thread::{MainThread, on_main},
};
use fuyu_system_integration::notify::Access;
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CFURL,
};
use objc2_foundation::{NSString, NSURL};

use super::{Dock, Icon, Label};

const DOCK: &str = "com.apple.dock";
const START_PATIENCE: Duration = Duration::from_secs(5);
const ANSWER_SECONDS: f32 = 0.5;
const UNSUPPORTED_ATTRIBUTE: i32 = -25_205;
const NO_VALUE: i32 = -25_212;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const CFDictionary) -> u8;
    fn AXUIElementCreateApplication(process: i32) -> *mut CFType;
    fn AXUIElementSetMessagingTimeout(element: *const CFType, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(
        element: *const CFType,
        attribute: *const CFString,
        value: *mut *mut CFType,
    ) -> i32;
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn LSCopyApplicationURLsForBundleIdentifier(
        bundle_id: *const CFString,
        error: *mut *mut CFType,
    ) -> *mut CFArray;
}

pub(super) struct System {
    main: MainThread,
}

impl System {
    pub fn new(main: MainThread) -> Self {
        Self { main }
    }
}

impl Dock for System {
    fn access(&self) -> Access {
        access_of(unsafe { AXIsProcessTrusted() })
    }

    fn ask(&self) -> Result<Access> {
        on_main(&self.main, START_PATIENCE, || {
            let prompt = CFString::from_static_str("AXTrustedCheckOptionPrompt");
            let options = CFDictionary::<CFString, CFBoolean>::from_slices(
                &[&*prompt],
                &[CFBoolean::new(true)],
            );
            let options: &CFDictionary = options.as_opaque();
            access_of(unsafe { AXIsProcessTrustedWithOptions(options) })
        })
    }

    fn path(&self, app: &str) -> Option<String> {
        autoreleasepool(|_| {
            let ns_app = NSString::from_str(app);
            let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&ns_app);
            if let Some(path) = running.iter().find_map(|running| {
                let url = running.bundleURL().or_else(|| running.executableURL())?;
                Some(url.path()?.to_string())
            }) {
                return Some(path);
            }
            installed_path(app)
        })
    }

    fn is_running(&self, app: &str) -> bool {
        autoreleasepool(|_| {
            let app = NSString::from_str(app);
            let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&app);
            running.iter().any(|running| !running.isTerminated())
        })
    }

    fn icons(&self, wanted: &dyn Fn(&str) -> bool) -> Option<Vec<Icon>> {
        autoreleasepool(|_| {
            let mut icons = Vec::new();
            let mut saw_any = false;
            let dock = dock()?;
            for list in children(&dock)? {
                for item in children(&list)? {
                    if let Some(path) = path_of(&item) {
                        saw_any = true;
                        if wanted(&path) {
                            icons.push(Icon {
                                path,
                                label: label_of(&item),
                            });
                        }
                    }
                }
            }
            saw_any.then_some(icons)
        })
    }
}

fn installed_path(app: &str) -> Option<String> {
    let cf_id = CFString::from_str(app);
    let raw = unsafe { LSCopyApplicationURLsForBundleIdentifier(&*cf_id, std::ptr::null_mut()) };
    let urls = unsafe { CFRetained::from_raw(NonNull::new(raw)?) };
    let urls: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(urls) };
    let first = urls.iter().next()?;
    let url: *const CFURL = first.downcast_ref::<CFURL>()?;
    let url = unsafe { &*url.cast::<NSURL>() };
    Some(url.path()?.to_string())
}

fn access_of(trusted: u8) -> Access {
    if trusted == 0 {
        Access::Denied
    } else {
        Access::Allowed
    }
}

fn dock() -> Option<CFRetained<CFType>> {
    let name = NSString::from_str(DOCK);
    let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&name);
    let process = running
        .iter()
        .find(|app| !app.isTerminated())?
        .processIdentifier();
    let element = NonNull::new(unsafe { AXUIElementCreateApplication(process) })?;
    let element = unsafe { CFRetained::from_raw(element) };
    unsafe { AXUIElementSetMessagingTimeout(&*element, ANSWER_SECONDS) };
    Some(element)
}

fn attribute(
    element: &CFType,
    name: &'static str,
) -> std::result::Result<Option<CFRetained<CFType>>, i32> {
    let name = CFString::from_static_str(name);
    let mut value: *mut CFType = std::ptr::null_mut();
    match unsafe { AXUIElementCopyAttributeValue(element, &*name, &mut value) } {
        0 => Ok(NonNull::new(value).map(|value| unsafe { CFRetained::from_raw(value) })),
        UNSUPPORTED_ATTRIBUTE | NO_VALUE => Ok(None),
        status => Err(status),
    }
}

fn children(element: &CFType) -> Option<Vec<CFRetained<CFType>>> {
    let Some(value) = attribute(element, "AXChildren").ok()? else {
        return Some(Vec::new());
    };
    let all = value.downcast_ref::<CFArray>()?;
    let all: &CFArray<CFType> = unsafe { all.cast_unchecked() };
    Some(all.iter().collect())
}

fn path_of(item: &CFType) -> Option<String> {
    let value = attribute(item, "AXURL").ok()??;
    let url: *const CFURL = value.downcast_ref::<CFURL>()?;
    let url = unsafe { &*url.cast::<NSURL>() };
    Some(url.path()?.to_string())
}

fn label_of(item: &CFType) -> Label {
    let Ok(value) = attribute(item, "AXStatusLabel") else {
        return Label::Unreadable;
    };
    let text = value.and_then(|value| Some(value.downcast_ref::<CFString>()?.to_string()));
    match text.as_deref().map(str::trim) {
        None | Some("") => Label::Bare,
        Some(text) => Label::Text(text.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn trust_flag_translates_to_denied_or_allowed() {
        assert_eq!(access_of(0), Access::Denied);
        assert_eq!(access_of(1), Access::Allowed);
    }

    #[test]
    #[ignore = "queries macOS LaunchServices and Dock off the main thread"]
    fn finder_resolves_off_main_thread_and_dock_reads_if_trusted() {
        let system = System::new(Arc::new(|work| work()));
        let resolved = std::thread::spawn(move || {
            let finder = system.path("com.apple.finder");
            let missing = system.path("com.example.not-installed-anywhere");
            let running = system.is_running("com.apple.finder");
            (finder, missing, running)
        })
        .join()
        .unwrap();
        assert_eq!(
            resolved.0.as_deref(),
            Some("/System/Library/CoreServices/Finder.app")
        );
        assert_eq!(resolved.1, None);
        let _ = resolved.2;
    }
}
