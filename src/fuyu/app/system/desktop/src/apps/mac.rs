use std::ffi::{c_char, c_int, c_void};

use fuyu_system_desktop::apps::App;

use super::{Programs, app_at};

type Id = *mut c_void;

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Id;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

unsafe extern "C" {
    fn proc_pidpath(process: c_int, buffer: *mut c_void, size: u32) -> c_int;
}

const PATH_BYTES: usize = 4096;

#[derive(Default)]
pub struct System;

impl System {
    pub fn behind(&self) -> Option<App> {
        self.front().filter(|app| !app.own)
    }
}

impl Programs for System {
    fn front(&self) -> Option<App> {
        front_process().and_then(program)
    }
}

pub(crate) fn program(process: c_int) -> Option<App> {
    let mut path = [0u8; PATH_BYTES];
    let written = unsafe { proc_pidpath(process, path.as_mut_ptr().cast(), PATH_BYTES as u32) };
    let written = usize::try_from(written)
        .ok()
        .filter(|written| *written > 0)?;
    let path = String::from_utf8_lossy(&path[..written]);
    let bundle = path
        .find(".app/")
        .map_or(path.as_ref(), |end| &path[..end + 4]);
    app_at(bundle, process as u32 == std::process::id())
}

pub(crate) fn front_process() -> Option<c_int> {
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let send: unsafe extern "C" fn(Id, Id) -> Id =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let number: unsafe extern "C" fn(Id, Id) -> c_int =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let workspace = send(
            objc_getClass(c"NSWorkspace".as_ptr()),
            sel_registerName(c"sharedWorkspace".as_ptr()),
        );
        let front = send(
            workspace,
            sel_registerName(c"frontmostApplication".as_ptr()),
        );
        let process = (!front.is_null())
            .then(|| number(front, sel_registerName(c"processIdentifier".as_ptr())));
        objc_autoreleasePoolPop(pool);
        process
    }
}
