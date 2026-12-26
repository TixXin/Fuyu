use std::{ffi::c_void, io};

const DESKTOP_READOBJECTS: u32 = 1;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn ProcessIdToSessionId(process: u32, session: *mut u32) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn OpenInputDesktop(flags: u32, inherit: i32, access: u32) -> *mut c_void;
    fn CloseDesktop(desktop: *mut c_void) -> i32;
}

pub fn available(need: &str) -> bool {
    let mut session = 0;
    if unsafe { ProcessIdToSessionId(std::process::id(), &mut session) } == 0 {
        panic!("查不到测试进程的会话号：{}", io::Error::last_os_error());
    }
    if session == 0 {
        eprintln!("跳过{need}，Windows 会话 0 没有交互桌面");
        return false;
    }
    let desktop = unsafe { OpenInputDesktop(0, 0, DESKTOP_READOBJECTS) };
    if desktop.is_null() {
        eprintln!("跳过{need}，无法打开输入桌面：{}", io::Error::last_os_error());
        return false;
    }
    if unsafe { CloseDesktop(desktop) } == 0 {
        panic!("关闭输入桌面句柄失败：{}", io::Error::last_os_error());
    }
    true
}
