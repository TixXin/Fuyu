use std::{
    ffi::{c_int, c_void},
    path::Path,
    ptr,
    thread,
    time::Duration,
};

use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::{NSArray, NSString};

use crate::{
    clipboard::Clipboard,
    keyboard::mac::is_password_focused,
    selection::{Program, mac},
};

use super::{Desk, SavedClipboard, Window, borrow_and_write, write_unrecorded};

const KEY_V: u16 = 9;
const KEY_RETURN: u16 = 36;
const KEY_ESCAPE: u16 = 53;
const MAC_SETTLE: Duration = Duration::from_millis(120);
const LOOKS_AGAIN: usize = 5;
const LOOKS_AGAIN_AFTER: Duration = Duration::from_millis(20);
const INCLUDING_WINDOW: u32 = 1 << 3;
const ALL_ITS_WINDOWS: usize = 1;
const AX_TIMEOUT: f32 = 0.3;

const REMOTE_APPS: [&str; 14] = [
    "microsoft remote desktop.app",
    "windows app.app",
    "parallels desktop.app",
    "vmware fusion.app",
    "utm.app",
    "virtualbox.app",
    "virtualboxvm.app",
    "teamviewer.app",
    "anydesk.app",
    "parsec.app",
    "rustdesk.app",
    "todesk.app",
    "sunloginclient.app",
    "screen sharing.app",
];

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(options: u32, relative_to: u32) -> *mut NSArray<AnyObject>;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: *const c_void;
    static kCFBooleanFalse: *const c_void;
    fn CFRelease(value: *const c_void);
    fn CFGetTypeID(value: *const c_void) -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFArrayGetCount(array: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementGetTypeID() -> usize;
    fn AXUIElementCreateApplication(pid: c_int) -> *const c_void;
    fn AXUIElementSetMessagingTimeout(element: *const c_void, seconds: f32) -> c_int;
    fn AXUIElementCopyAttributeValue(
        element: *const c_void,
        attribute: *const c_void,
        value: *mut *const c_void,
    ) -> c_int;
    fn AXUIElementSetAttributeValue(
        element: *const c_void,
        attribute: *const c_void,
        value: *const c_void,
    ) -> c_int;
    fn AXUIElementPerformAction(element: *const c_void, action: *const c_void) -> c_int;
    fn _AXUIElementGetWindow(element: *const c_void, window: *mut u32) -> c_int;
}

struct Held(*const c_void);

impl Drop for Held {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

fn is_remote_app(path: &str) -> bool {
    let trimmed = path.trim_end_matches('/');
    let name = Path::new(trimmed)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    REMOTE_APPS.contains(&name.as_str())
}

fn settle_duration(duration: Duration) -> Duration {
    if duration < Duration::from_millis(20) {
        duration
    } else {
        duration.max(MAC_SETTLE)
    }
}

fn other_in_front(
    own: u32,
    mut front: impl FnMut() -> Option<u32>,
    mut rest: impl FnMut(),
) -> Option<u32> {
    for _ in 0..LOOKS_AGAIN {
        let seen = front();
        if seen.is_some_and(|process| process != own) {
            return seen;
        }
        rest();
    }
    front()
}

#[derive(Clone, Default)]
pub struct System {
    clipboard: Option<Clipboard>,
}

impl System {
    pub fn new(clipboard: Option<Clipboard>) -> Self {
        Self { clipboard }
    }
}

fn target(own: u32, process: u32, path: &str, number: Option<u32>) -> Option<Window> {
    let program = Program {
        path: path.to_owned(),
        class: String::new(),
    };
    Some(Window {
        id: number? as isize,
        own: process == own,
        elevated: false,
        remote: is_remote_app(path),
        secret: program.keeps_secrets(),
    })
}

fn window_owner(id: u64) -> Option<u32> {
    let wanted = u32::try_from(id).ok().filter(|&number| number != 0)?;
    autoreleasepool(|_| {
        let raw = unsafe { CGWindowListCopyWindowInfo(INCLUDING_WINDOW, wanted) };
        let list = unsafe { Retained::from_raw(raw) }?;
        let number_key = NSString::from_str("kCGWindowNumber");
        let owner_key = NSString::from_str("kCGWindowOwnerPID");
        for dict in list.to_vec() {
            let number: Option<Retained<AnyObject>> =
                unsafe { msg_send![&*dict, objectForKey: &*number_key] };
            let seen: u64 = match number {
                Some(value) => unsafe { msg_send![&*value, unsignedLongLongValue] },
                None => continue,
            };
            if seen != id {
                continue;
            }
            let owner: Option<Retained<AnyObject>> =
                unsafe { msg_send![&*dict, objectForKey: &*owner_key] };
            let pid: i64 = unsafe { msg_send![&*owner?, longLongValue] };
            return u32::try_from(pid).ok().filter(|&process| process > 0);
        }
        None
    })
}

fn attribute(element: *const c_void, name: &str) -> Option<Held> {
    let key = NSString::from_str(name);
    let mut value = ptr::null();
    let status = unsafe {
        AXUIElementCopyAttributeValue(element, Retained::as_ptr(&key).cast(), &mut value)
    };
    (status == 0 && !value.is_null()).then_some(Held(value))
}

fn set_flag(element: *const c_void, name: &str, value: bool) -> bool {
    let key = NSString::from_str(name);
    let flag = unsafe { if value { kCFBooleanTrue } else { kCFBooleanFalse } };
    unsafe { AXUIElementSetAttributeValue(element, Retained::as_ptr(&key).cast(), flag) == 0 }
}

fn raise_ax(element: *const c_void) -> bool {
    let action = NSString::from_str("AXRaise");
    unsafe { AXUIElementPerformAction(element, Retained::as_ptr(&action).cast()) == 0 }
}

fn activate_process(pid: u32, options: usize) -> bool {
    let Ok(pid) = c_int::try_from(pid) else {
        return false;
    };
    autoreleasepool(|_| {
        let Some(cls) = AnyClass::get(c"NSRunningApplication") else {
            return false;
        };
        let app: Option<Retained<AnyObject>> =
            unsafe { msg_send![cls, runningApplicationWithProcessIdentifier: pid] };
        app.is_some_and(|app| unsafe { msg_send![&*app, activateWithOptions: options] })
    })
}

fn focus_window(id: u64) -> bool {
    let Some(pid) = window_owner(id).filter(|&pid| pid != std::process::id()) else {
        return false;
    };
    let Ok(wanted) = u32::try_from(id) else {
        return false;
    };
    if !mac::can_read_focus() {
        return activate_process(pid, ALL_ITS_WINDOWS);
    }
    let Ok(raw_pid) = c_int::try_from(pid) else {
        return false;
    };
    autoreleasepool(|_| {
        let app = unsafe { AXUIElementCreateApplication(raw_pid) };
        if app.is_null() {
            return activate_process(pid, ALL_ITS_WINDOWS);
        }
        let app = Held(app);
        unsafe { AXUIElementSetMessagingTimeout(app.0, AX_TIMEOUT) };
        let mut target_ax: *const c_void = ptr::null();
        let list = attribute(app.0, "AXWindows");
        if let Some(list) = &list
            && unsafe { CFGetTypeID(list.0) == CFArrayGetTypeID() }
        {
            let count = unsafe { CFArrayGetCount(list.0) };
            for index in 0..count {
                let item = unsafe { CFArrayGetValueAtIndex(list.0, index) };
                if item.is_null() || unsafe { CFGetTypeID(item) != AXUIElementGetTypeID() } {
                    continue;
                }
                let mut number = 0u32;
                if unsafe { _AXUIElementGetWindow(item, &mut number) } == 0 && number == wanted {
                    target_ax = item;
                    break;
                }
            }
        }
        let mut lifted = false;
        if !target_ax.is_null() {
            unsafe { AXUIElementSetMessagingTimeout(target_ax, AX_TIMEOUT) };
            if attribute(target_ax, "AXMinimized")
                .is_some_and(|flag| unsafe { flag.0 == kCFBooleanTrue })
            {
                let _ = set_flag(target_ax, "AXMinimized", false);
            }
            let main = set_flag(target_ax, "AXMain", true);
            let raised = raise_ax(target_ax);
            lifted = main || raised;
        }
        let options = if lifted { 0 } else { ALL_ITS_WINDOWS };
        let activated = activate_process(pid, options);
        if activated && lifted && !target_ax.is_null() {
            let _ = raise_ax(target_ax);
        }
        activated || lifted
    })
}

impl Desk for System {
    fn unlocked(&self) -> bool {
        matches!(app_system_machine::power::is_locked(), Ok(false))
    }

    fn front(&self) -> Option<Window> {
        let own = std::process::id();
        let rest = || thread::sleep(LOOKS_AGAIN_AFTER);
        let process = other_in_front(own, mac::front_process, rest)?;
        let path = mac::path_of(process).unwrap_or_default();
        target(own, process, &path, mac::focused_window(process))
    }

    fn window(&self, id: u64) -> Option<Window> {
        let wanted = u32::try_from(id).ok()?;
        let process = window_owner(id)?;
        let path = mac::path_of(process).unwrap_or_default();
        target(std::process::id(), process, &path, Some(wanted))
    }

    fn focus(&self, id: u64) -> bool {
        focus_window(id)
    }

    fn is_password(&self, _window: Window) -> bool {
        is_password_focused()
    }

    fn write_preserving(&self, text: &str) -> Option<Box<dyn SavedClipboard>> {
        borrow_and_write(self.clipboard.as_ref(), text)
    }

    fn write_unrecorded(&self, text: &str) -> bool {
        write_unrecorded(self.clipboard.as_ref(), text)
    }

    fn paste(&self) {
        mac::tap(KEY_V, mac::COMMAND);
    }

    fn enter(&self) {
        mac::tap(KEY_RETURN, 0);
    }

    fn command_enter(&self) {
        mac::tap(KEY_RETURN, mac::COMMAND);
    }

    fn escape(&self) {
        mac::tap(KEY_ESCAPE, 0);
    }

    fn may_send_keys(&self) -> bool {
        mac::may_post_events() && mac::can_read_focus()
    }

    fn pause(&self, duration: Duration) {
        thread::sleep(settle_duration(duration));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_windows_of_the_same_process_are_different_targets() {
        let window = |number| target(7, 42, "/Applications/Editor.app", number);
        assert_ne!(window(Some(17)), window(Some(18)));
        assert_eq!(window(None), None);
    }

    #[test]
    fn mac_secret_apps_are_flagged_on_windows() {
        let secret = target(7, 42, "/Applications/1Password.app", Some(17)).unwrap();
        assert!(secret.secret);
        let editor = target(7, 42, "/Applications/Editor.app", Some(17)).unwrap();
        assert!(!editor.secret);
    }

    #[test]
    fn mac_remote_desktop_and_vm_apps_are_recognized() {
        for path in [
            "/Applications/Windows App.app",
            "/Applications/Microsoft Remote Desktop.app/",
            "/Applications/Parallels Desktop.app",
            "/Applications/VMware Fusion.app",
            "/Applications/UTM.app",
            "/Applications/RustDesk.app",
            "/System/Library/CoreServices/Applications/Screen Sharing.app",
            &mac::bundle_or_path(
                "/Applications/VirtualBox.app/Contents/Resources/VirtualBoxVM.app/Contents/MacOS/VirtualBoxVM",
            ),
        ] {
            assert!(is_remote_app(path), "{path}");
        }
        for path in [
            "/Applications/Safari.app",
            "/System/Applications/Utilities/Terminal.app",
            "/Applications/Visual Studio Code.app",
            "",
        ] {
            assert!(!is_remote_app(path), "{path}");
        }
    }

    #[test]
    fn a_program_that_comes_back_a_moment_later_still_gets_the_paste() {
        const OWN: u32 = 7;
        let look = |answers: &[Option<u32>]| {
            let (mut looks, mut rests) = (0, 0);
            let front = || {
                looks += 1;
                answers[(looks - 1).min(answers.len() - 1)]
            };
            let seen = other_in_front(OWN, front, || rests += 1);
            (seen, rests)
        };
        assert_eq!(look(&[Some(42)]), (Some(42), 0));
        assert_eq!(look(&[Some(OWN), None, Some(42)]), (Some(42), 2));
        assert_eq!(look(&[Some(OWN)]), (Some(OWN), LOOKS_AGAIN));
        assert_eq!(look(&[None]), (None, LOOKS_AGAIN));
    }

    #[test]
    fn mac_paste_waits_at_least_mac_settle_while_keeping_remote_delay() {
        assert_eq!(
            settle_duration(Duration::from_millis(4)),
            Duration::from_millis(4)
        );
        assert_eq!(
            settle_duration(Duration::from_millis(70)),
            Duration::from_millis(120)
        );
        assert_eq!(
            settle_duration(Duration::from_millis(350)),
            Duration::from_millis(350)
        );
    }
}
