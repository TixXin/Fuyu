use std::sync::atomic::{AtomicBool, Ordering};

pub const FAULT: u8 = 102;
pub const OUT_OF_STACK: u8 = 103;

const STACK_MARGIN: usize = 64 * 1024;

static LEAVING: AtomicBool = AtomicBool::new(false);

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
    if LEAVING.swap(true, Ordering::SeqCst) {
        leave(FAULT);
    }
    let addr = if info.is_null() { 0 } else { unsafe { (*info).si_addr as usize } };
    let code = if matches!(signal, libc::SIGSEGV | libc::SIGBUS) && is_stack_overflow(addr) {
        OUT_OF_STACK
    } else {
        FAULT
    };
    leave(code);
}

type Handler = extern "C" fn(libc::c_int, *mut libc::siginfo_t, *mut libc::c_void);

pub fn arm() {
    catch(on_signal);
}

fn catch(handler: Handler) {
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        libc::sigemptyset(&mut action.sa_mask);
        action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK | libc::SA_NODEFER;
        action.sa_sigaction = handler as *const () as libc::sighandler_t;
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
    use std::{
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    use super::*;

    const HOW: &str = "FUYU_NEXT_TEST_CRASH";
    const LOG: &str = "FUYU_NEXT_TEST_LOG";
    const MAC_HOW: &str = "FUYU_NEXT_TEST_MAC_CRASH";
    const SECOND: u8 = 99;
    const STUCK_AFTER: Duration = Duration::from_secs(20);

    extern "C" fn faults_again(_: libc::c_int, _: *mut libc::siginfo_t, _: *mut libc::c_void) {
        static SEEN: AtomicBool = AtomicBool::new(false);
        if SEEN.swap(true, Ordering::SeqCst) {
            leave(SECOND);
        }
        touch_nothing();
        leave(0);
    }

    #[test]
    fn mac_crash_for_real() {
        let Ok(how) = std::env::var(MAC_HOW) else { return };
        arm();
        if how.starts_with("again") {
            catch(faults_again);
        }
        match how.as_str() {
            "again after a fault" => touch_nothing(),
            "again after a trap" => unsafe {
                libc::raise(libc::SIGTRAP);
            },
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
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = command.spawn().unwrap();
        let begun = Instant::now();
        loop {
            if let Some(ended) = child.try_wait().unwrap() {
                return ended.code();
            }
            if begun.elapsed() > STUCK_AFTER {
                child.kill().unwrap();
                child.wait().unwrap();
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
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

    #[test]
    fn a_second_fault_while_it_is_leaving_does_not_hang_it() {
        for how in ["again after a fault", "again after a trap"] {
            assert_eq!(mac_ends_with(how), Some(i32::from(SECOND)), "{how}");
        }
    }
}
