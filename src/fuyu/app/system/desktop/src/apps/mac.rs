use std::ffi::{c_int, c_void};

use fuyu_system_desktop::apps::App;
use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};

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
}

pub(crate) fn program(process: c_int) -> Option<App> {
    if process <= 0 {
        return None;
    }
    let mut path = [0u8; PATH_BYTES];
    let written = unsafe { proc_pidpath(process, path.as_mut_ptr().cast(), PATH_BYTES as u32) };
    let written = usize::try_from(written)
        .ok()
        .filter(|written| *written > 0)?;
    let path = String::from_utf8_lossy(&path[..written]);
    app_at(bundle_path(&path), process as u32 == std::process::id())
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

pub(crate) fn front_process() -> Option<c_int> {
    autoreleasepool(|_| {
        let workspace_cls = AnyClass::get(c"NSWorkspace")?;
        let workspace: Option<Retained<AnyObject>> =
            unsafe { msg_send![workspace_cls, sharedWorkspace] };
        let workspace = workspace?;
        let running: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*workspace, runningApplications] };
        let running = running?;
        let count: usize = unsafe { msg_send![&*running, count] };
        for index in 0..count {
            let app: Option<Retained<AnyObject>> =
                unsafe { msg_send![&*running, objectAtIndex: index] };
            let Some(app) = app else { continue };
            let active: bool = unsafe { msg_send![&*app, isActive] };
            if active {
                let pid: c_int = unsafe { msg_send![&*app, processIdentifier] };
                return Some(pid);
            }
        }
        None
    })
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
