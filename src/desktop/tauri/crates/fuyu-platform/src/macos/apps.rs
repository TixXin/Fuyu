use std::ptr::NonNull;

use block2::RcBlock;
use objc2::{
    rc::{autoreleasepool, Retained},
    runtime::{AnyClass, AnyObject},
};
use objc2_app_kit::{NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_core_foundation::{CFArray, CFRetained, CFString, CFType};
use objc2_foundation::{NSString, NSURL};

extern "C" {
    fn responsibility_get_pid_responsible_for_pid(pid: i32) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFGetTypeID(cf: *const CFType) -> usize;
    fn CFURLGetTypeID() -> usize;
}

#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    fn LSCopyApplicationURLsForBundleIdentifier(bundle_id: *const CFString, error: *mut *mut CFType) -> *mut CFArray;
}

fn path_of(app: &NSRunningApplication) -> Option<String> {
    let url = app.bundleURL().or_else(|| app.executableURL())?;
    Some(url.path()?.to_string())
}

fn frontmost_app() -> Option<Retained<NSRunningApplication>> {
    NSWorkspace::sharedWorkspace().runningApplications().iter().find(|app| app.isActive())
}

fn installed_path_for_bundle_id(id: &str) -> Option<String> {
    autoreleasepool(|_| {
        let cf_id = CFString::from_str(id);
        let raw = unsafe { LSCopyApplicationURLsForBundleIdentifier(&*cf_id, std::ptr::null_mut()) };
        let urls = unsafe { CFRetained::from_raw(NonNull::new(raw)?) };
        if urls.count() <= 0 {
            return None;
        }
        let item = unsafe { urls.value_at_index(0) }.cast::<CFType>();
        if item.is_null() || unsafe { CFGetTypeID(item) != CFURLGetTypeID() } {
            return None;
        }
        let url: &NSURL = unsafe { &*item.cast::<NSURL>() };
        Some(url.path()?.to_string())
    })
}

pub fn frontmost_pid() -> Option<i32> {
    autoreleasepool(|_| Some(frontmost_app()?.processIdentifier()))
}

pub fn frontmost_path() -> Option<String> {
    autoreleasepool(|_| frontmost_app().as_deref().and_then(path_of))
}

pub fn path_for_bundle_id(id: &str) -> Option<String> {
    autoreleasepool(|_| {
        let ns_id = NSString::from_str(id);
        let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&ns_id);
        if let Some(path) = running.iter().find_map(|app| path_of(&app)) {
            return Some(path);
        }
        installed_path_for_bundle_id(id)
    })
}

pub fn pid_for_bundle_id(id: &str) -> Option<i32> {
    autoreleasepool(|_| {
        let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(id));
        running.iter().find(|app| !app.isTerminated()).map(|app| app.processIdentifier())
    })
}

pub fn path(pid: i32) -> Option<String> {
    autoreleasepool(|_| NSRunningApplication::runningApplicationWithProcessIdentifier(pid).as_deref().and_then(path_of))
}

pub fn bundle_id(pid: i32) -> Option<String> {
    autoreleasepool(|_| {
        Some(
            NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?
                .bundleIdentifier()?
                .to_string(),
        )
    })
}

pub fn activate(pid: i32) -> bool {
    autoreleasepool(|_| {
        NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
            .is_some_and(|app| app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows))
    })
}

pub fn activate_main_window(pid: i32) -> bool {
    autoreleasepool(|_| {
        NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
            .is_some_and(|app| app.activateWithOptions(NSApplicationActivationOptions::empty()))
    })
}

pub fn is_running(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    autoreleasepool(|_| {
        NSRunningApplication::runningApplicationWithProcessIdentifier(pid).is_some_and(|app| !app.isTerminated())
    })
}

pub struct ActiveAppObserver {
    observer: Retained<AnyObject>,
}

unsafe impl Send for ActiveAppObserver {}

impl Drop for ActiveAppObserver {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            let Some(workspace_cls) = AnyClass::get(c"NSWorkspace") else {
                return;
            };
            let workspace: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![workspace_cls, sharedWorkspace] };
            let Some(workspace) = workspace else {
                return;
            };
            let center: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![&*workspace, notificationCenter] };
            let Some(center) = center else {
                return;
            };
            let _: () = unsafe { objc2::msg_send![&*center, removeObserver: &*self.observer] };
        });
    }
}

fn activated_pid_from_notification(note: *mut AnyObject) -> Option<i32> {
    if note.is_null() {
        return frontmost_pid();
    }
    let user_info: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![note, userInfo] };
    if let Some(user_info) = user_info {
        let key = NSString::from_str("NSWorkspaceApplicationKey");
        let app: Option<Retained<NSRunningApplication>> =
            unsafe { objc2::msg_send![&*user_info, objectForKey: &*key] };
        if let Some(app) = app {
            return Some(app.processIdentifier());
        }
    }
    frontmost_pid()
}

pub fn watch_active_app_changes(on_activate: impl Fn(i32) + Send + Sync + 'static) -> Option<ActiveAppObserver> {
    autoreleasepool(|_| {
        let workspace_cls = AnyClass::get(c"NSWorkspace")?;
        let workspace: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![workspace_cls, sharedWorkspace] };
        let workspace = workspace?;
        let center: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![&*workspace, notificationCenter] };
        let center = center?;
        let name = NSString::from_str("NSWorkspaceDidActivateApplicationNotification");
        let handler = RcBlock::new(move |note: *mut AnyObject| {
            autoreleasepool(|_| {
                if let Some(pid) = activated_pid_from_notification(note) {
                    on_activate(pid);
                }
            });
        });
        let observer: Option<Retained<AnyObject>> = unsafe {
            objc2::msg_send![
                &*center,
                addObserverForName: &*name,
                object: std::ptr::null::<AnyObject>(),
                queue: std::ptr::null::<AnyObject>(),
                usingBlock: &*handler
            ]
        };
        observer.map(|observer| ActiveAppObserver { observer })
    })
}

fn executable_of(app: &NSRunningApplication) -> Option<String> {
    Some(app.executableURL()?.path()?.to_string())
}

pub fn regular_apps() -> Vec<(u32, String)> {
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .filter(|app| app.activationPolicy() == NSApplicationActivationPolicy::Regular)
            .filter_map(|app| Some((u32::try_from(app.processIdentifier()).ok()?, executable_of(&app)?)))
            .collect()
    })
}

pub fn responsible_pid(pid: i32) -> i32 {
    let responsible = unsafe { responsibility_get_pid_responsible_for_pid(pid) };
    if responsible > 0 {
        responsible
    } else {
        pid
    }
}

pub fn outer_app_name(path: &str) -> Option<String> {
    let bundle = path.split('/').find(|part| part.len() > ".app".len() && part.ends_with(".app"))?;
    Some(bundle.trim_end_matches(".app").to_string())
}

pub fn display_name(pid: i32) -> Option<String> {
    autoreleasepool(|_| {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid);
        let from_path = app.as_deref().and_then(path_of).as_deref().and_then(outer_app_name);
        from_path.or_else(|| Some(app?.localizedName()?.to_string()))
    })
}

#[cfg(test)]
mod tests {
    use super::{
        frontmost_path, frontmost_pid, installed_path_for_bundle_id, is_running, outer_app_name, path_for_bundle_id,
        pid_for_bundle_id, watch_active_app_changes,
    };

    #[test]
    fn helpers_are_named_after_the_outermost_app() {
        let helper = "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Helpers/Google Chrome Helper.app";
        assert_eq!(outer_app_name(helper).as_deref(), Some("Google Chrome"));
        assert_eq!(outer_app_name("/System/Applications/FaceTime.app").as_deref(), Some("FaceTime"));
        assert_eq!(outer_app_name("/usr/libexec/coreaudiod"), None);
    }

    #[test]
    fn bundle_ids_resolve_to_their_app() {
        assert_eq!(path_for_bundle_id("com.apple.finder").as_deref(), Some("/System/Library/CoreServices/Finder.app"));
        assert_eq!(path_for_bundle_id("com.example.not-installed-anywhere"), None);
    }

    #[test]
    fn app_lookups_work_off_main_thread() {
        let handle = std::thread::spawn(|| {
            let _ = frontmost_pid();
            let _ = frontmost_path();
            (
                installed_path_for_bundle_id("com.apple.finder"),
                installed_path_for_bundle_id("com.example.not-installed-anywhere"),
            )
        });
        assert_eq!(
            handle.join().ok(),
            Some((Some("/System/Library/CoreServices/Finder.app".to_string()), None))
        );
    }

    #[test]
    fn running_check_and_activation_observer_behave_safely() {
        assert!(!is_running(0));
        assert!(!is_running(-1));
        assert!(!is_running(i32::MAX));
        if let Some(finder_pid) = pid_for_bundle_id("com.apple.finder") {
            assert!(is_running(finder_pid));
        }
        let observer = watch_active_app_changes(|_| {});
        assert!(observer.is_some());
        drop(observer);
    }
}
