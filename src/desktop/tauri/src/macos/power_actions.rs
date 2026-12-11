use std::{
    ffi::{c_void, CStr},
    process::Command,
    thread,
    time::Duration,
};

const LOGIN_FRAMEWORK: &CStr = c"/System/Library/PrivateFrameworks/login.framework/Versions/Current/login";
const LOCK_SYMBOL: &CStr = c"SACLockScreenImmediate";
const SLEEP_DELAY: Duration = Duration::from_millis(500);

pub(crate) fn lock_screen() -> Result<(), String> {
    let handle = unsafe { libc::dlopen(LOGIN_FRAMEWORK.as_ptr(), libc::RTLD_LAZY) };
    if handle.is_null() {
        return Err("macOS does not offer the lock screen to apps here.".to_owned());
    }
    let symbol = unsafe { libc::dlsym(handle, LOCK_SYMBOL.as_ptr()) };
    if symbol.is_null() {
        return Err("macOS does not offer the lock screen to apps here.".to_owned());
    }
    let lock = unsafe { std::mem::transmute::<*mut c_void, extern "C" fn() -> i32>(symbol) };
    lock();
    Ok(())
}

pub(crate) fn sleep() -> Result<(), String> {
    thread::spawn(|| {
        thread::sleep(SLEEP_DELAY);
        let _ = pmset("sleepnow");
    });
    Ok(())
}

pub(crate) fn display_off() -> Result<(), String> {
    pmset("displaysleepnow")
}

fn pmset(action: &str) -> Result<(), String> {
    let status = Command::new("/usr/bin/pmset").arg(action).status().map_err(|error| format!("Could not run pmset: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("pmset {action} failed with {status}"))
    }
}
