pub const FAULT: u8 = 102;
pub const OUT_OF_STACK: u8 = 103;

const STACK_MARGIN: usize = 64 * 1024;

pub fn leave(code: u8) {
    unsafe { libc::_exit(i32::from(code)) }
}

fn near_stack_bottom(addr: usize, top: usize, size: usize, margin: usize) -> bool {
    if addr == 0 || top == 0 || size == 0 || size > top {
        return false;
    }
    let bottom = top - size;
    let low = bottom.saturating_sub(margin);
    let high = bottom.saturating_add(margin);
    (low..=high).contains(&addr)
}

fn is_stack_overflow(addr: usize) -> bool {
    let current = unsafe { libc::pthread_self() };
    let top = unsafe { libc::pthread_get_stackaddr_np(current) } as usize;
    let size = unsafe { libc::pthread_get_stacksize_np(current) };
    near_stack_bottom(addr, top, size, STACK_MARGIN)
}

extern "C" fn on_signal(signal: libc::c_int, info: *mut libc::siginfo_t, _: *mut libc::c_void) {
    let addr = if info.is_null() { 0 } else { unsafe { (*info).si_addr as usize } };
    let code = if matches!(signal, libc::SIGSEGV | libc::SIGBUS) && is_stack_overflow(addr) {
        OUT_OF_STACK
    } else {
        FAULT
    };
    leave(code);
}

pub fn arm() {
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        libc::sigfillset(&mut action.sa_mask);
        action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
        action.sa_sigaction = on_signal as *const () as libc::sighandler_t;
        for signal in [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGABRT, libc::SIGTRAP] {
            libc::sigaction(signal, &action, std::ptr::null_mut());
        }
    }
}

#[cfg(test)]
pub fn touch_nothing() {
    unsafe { std::ptr::null_mut::<u8>().write_volatile(1) }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    const HOW: &str = "FUYU_NEXT_TEST_CRASH";
    const LOG: &str = "FUYU_NEXT_TEST_LOG";
    const MAC_HOW: &str = "FUYU_NEXT_TEST_MAC_CRASH";

    #[test]
    fn mac_crash_for_real() {
        let Ok(how) = std::env::var(MAC_HOW) else { return };
        arm();
        match how.as_str() {
            "trap" => unsafe {
                libc::raise(libc::SIGTRAP);
            },
            "abort" => std::process::abort(),
            "ill" => unsafe {
                libc::raise(libc::SIGILL);
            },
            "fpe" => unsafe {
                libc::raise(libc::SIGFPE);
            },
            _ => unsafe {
                libc::raise(libc::SIGBUS);
            },
        }
    }

    fn ends_with(how: &str, log: &std::path::Path) -> Option<i32> {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["--exact", "crash::tests::crash_for_real", "--nocapture"]).env(HOW, how).env(LOG, log);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().code()
    }

    fn mac_ends_with(how: &str) -> Option<i32> {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["--exact", "crash::os::tests::mac_crash_for_real", "--nocapture"]).env(MAC_HOW, how);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().code()
    }

    #[test]
    fn stack_overflow_range_excludes_null_and_matches_guard_zone() {
        let top = 0x1_6fd0_0000usize;
        let size = 512 * 1024;
        let bottom = top - size;
        assert!(!near_stack_bottom(0, top, size, STACK_MARGIN));
        assert!(!near_stack_bottom(bottom, 0, size, STACK_MARGIN));
        assert!(!near_stack_bottom(bottom, top, 0, STACK_MARGIN));
        assert!(near_stack_bottom(bottom - 16, top, size, STACK_MARGIN));
        assert!(near_stack_bottom(bottom + 16, top, size, STACK_MARGIN));
        assert!(!near_stack_bottom(bottom - STACK_MARGIN - 1, top, size, STACK_MARGIN));
        assert!(!near_stack_bottom(top - 64, top, size, STACK_MARGIN));
    }

    #[test]
    fn a_fault_or_a_full_stack_ends_it_without_a_dialog() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("fuyu.log");
        assert_eq!(ends_with("fault", &log), Some(i32::from(FAULT)));
        assert_eq!(ends_with("dig", &log), Some(i32::from(OUT_OF_STACK)));
        for how in ["trap", "abort", "ill", "fpe", "bus"] {
            assert_eq!(mac_ends_with(how), Some(i32::from(FAULT)), "{how}");
        }
    }
}
