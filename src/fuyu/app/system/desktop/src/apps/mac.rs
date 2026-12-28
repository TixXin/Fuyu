use std::{
    ffi::{c_int, c_void},
    path::Path,
};

pub(crate) use app_system_base::front::process as front_process;
use fuyu_system_desktop::apps::App;
use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::NSString;

use super::{Programs, app_at};

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

unsafe extern "C" {
    fn proc_pidpath(process: c_int, buffer: *mut c_void, size: u32) -> c_int;
}

const PATH_BYTES: usize = 4096;

#[derive(Default)]
pub struct System;

impl System {
    pub fn behind(&self) -> Option<App> {
        match self.front() {
            Some(app) if !app.own => Some(app),
            _ => crate::windows::first_other_pid().and_then(program),
        }
    }
}

impl Programs for System {
    fn front(&self) -> Option<App> {
        front_process().and_then(program)
    }

    fn follow(self: std::sync::Arc<Self>) -> Box<dyn Fn() -> Option<App> + Send> {
        let watch = app_system_base::front::follow();
        Box::new(move || watch.process().and_then(program))
    }
}

fn pid_path(process: c_int) -> Option<String> {
    let mut path = [0u8; PATH_BYTES];
    let written = unsafe { proc_pidpath(process, path.as_mut_ptr().cast(), PATH_BYTES as u32) };
    let written = usize::try_from(written)
        .ok()
        .filter(|written| *written > 0)?;
    Some(String::from_utf8_lossy(&path[..written]).into_owned())
}

fn running_app_path(process: c_int) -> Option<String> {
    autoreleasepool(|_| {
        let cls = AnyClass::get(c"NSRunningApplication")?;
        let app: Option<Retained<AnyObject>> =
            unsafe { msg_send![cls, runningApplicationWithProcessIdentifier: process] };
        let app = app?;
        let terminated: bool = unsafe { msg_send![&*app, isTerminated] };
        if terminated {
            return None;
        }
        let url: Option<Retained<AnyObject>> = unsafe { msg_send![&*app, bundleURL] };
        let url = url.or_else(|| unsafe { msg_send![&*app, executableURL] })?;
        let path: Option<Retained<AnyObject>> = unsafe { msg_send![&*url, path] };
        let path = path?.downcast::<NSString>().ok()?.to_string();
        (!path.is_empty()).then_some(path)
    })
}

pub(crate) fn running_from(bundle: &Path) -> Vec<u32> {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let wanted = real(bundle);
    autoreleasepool(|_| {
        let Some(cls) = AnyClass::get(c"NSWorkspace") else {
            return Vec::new();
        };
        let workspace: Retained<AnyObject> = unsafe { msg_send![cls, sharedWorkspace] };
        let running: Retained<AnyObject> = unsafe { msg_send![&*workspace, runningApplications] };
        let count: usize = unsafe { msg_send![&*running, count] };
        (0..count)
            .filter_map(|at| {
                let app: Retained<AnyObject> = unsafe { msg_send![&*running, objectAtIndex: at] };
                let process: c_int = unsafe { msg_send![&*app, processIdentifier] };
                let path = running_app_path(process)?;
                if real(Path::new(&path)) != wanted {
                    return None;
                }
                u32::try_from(process).ok()
            })
            .collect()
    })
}

fn program_with(
    process: c_int,
    primary: impl FnOnce(c_int) -> Option<String>,
    fallback: impl FnOnce(c_int) -> Option<String>,
) -> Option<App> {
    if process <= 0 {
        return None;
    }
    let path = primary(process).or_else(|| fallback(process))?;
    app_at(bundle_path(&path), process as u32 == std::process::id())
}

pub(crate) fn program(process: c_int) -> Option<App> {
    program_with(process, pid_path, running_app_path)
}

fn bundle_path(path: &str) -> &str {
    let bytes = path.as_bytes();
    let lower = path.to_ascii_lowercase();
    let mut start = 0;
    while let Some(offset) = lower[start..].find(".app/") {
        let at = start + offset;
        if at > 0 && bytes[at - 1] != b'/' {
            return &path[..at + 4];
        }
        start = at + 5;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_resolve_to_the_outermost_app_bundle() {
        let helper = "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Helpers/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper";
        assert_eq!(bundle_path(helper), "/Applications/Google Chrome.app");
        assert_eq!(
            bundle_path("/Users/测试/工具.APP/Contents/MacOS/tool"),
            "/Users/测试/工具.APP"
        );
        assert_eq!(bundle_path("/usr/bin/zsh"), "/usr/bin/zsh");
        assert_eq!(bundle_path("/tmp/.app/bin/tool"), "/tmp/.app/bin/tool");
    }

    #[test]
    fn invalid_pids_produce_no_program() {
        assert_eq!(program(0), None);
        assert_eq!(program(-1), None);
    }

    #[test]
    fn running_app_resolves_even_when_proc_pidpath_is_denied() {
        let via_fallback = program_with(
            7,
            |_| None,
            |_| Some("/Applications/Safari.app/Contents/MacOS/Safari".into()),
        )
        .unwrap();
        assert_eq!(via_fallback.name, "Safari");
        assert_eq!(via_fallback.path, "/Applications/Safari.app");
        assert!(!via_fallback.own);
    }

    #[test]
    #[ignore = "queries live macOS running process and workspace"]
    fn this_process_and_frontmost_can_be_read_off_main_thread() {
        let own = program(std::process::id() as c_int).expect("this process");
        assert!(own.own);
        let _ = std::thread::spawn(|| {
            let _ = System.front();
            let _ = System.behind();
        })
        .join();
    }
}
