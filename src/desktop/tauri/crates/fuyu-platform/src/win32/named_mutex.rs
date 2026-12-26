use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE},
        System::Threading::{CreateMutexW, OpenMutexW, MUTEX_ALL_ACCESS, SYNCHRONIZATION_SYNCHRONIZE},
    },
};

pub fn exists(name: &str) -> bool {
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(name)) } {
        Ok(handle) => {
            let _ = unsafe { CloseHandle(handle) };
            true
        }
        Err(_) => false,
    }
}

pub fn out_of_reach(name: &str) -> bool {
    match unsafe { OpenMutexW(MUTEX_ALL_ACCESS, false, &HSTRING::from(name)) } {
        Ok(handle) => {
            let _ = unsafe { CloseHandle(handle) };
            false
        }
        Err(error) => error.code() == E_ACCESSDENIED,
    }
}

pub struct Held(HANDLE);

unsafe impl Send for Held {}
unsafe impl Sync for Held {}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub fn hold(name: &str) -> Option<Held> {
    unsafe { CreateMutexW(None, false, &HSTRING::from(name)) }.ok().map(Held)
}

pub fn claim(name: &str) -> Option<Held> {
    let name = HSTRING::from(name);
    let held = Held(unsafe { CreateMutexW(None, false, &name) }.ok()?);
    let taken = unsafe { windows::Win32::Foundation::GetLastError() } == windows::Win32::Foundation::ERROR_ALREADY_EXISTS;
    (!taken).then_some(held)
}

#[cfg(test)]
mod tests {
    use super::{claim, exists, hold};

    #[test]
    fn a_mutex_is_seen_only_while_some_process_holds_it() {
        let name = format!("fuyu-test-mutex-{}", std::process::id());
        assert!(!exists(&name));
        let held = hold(&name).expect("create the mutex");
        assert!(exists(&name));
        let second = hold(&name).expect("open it a second time");
        drop(held);
        assert!(exists(&name));
        drop(second);
        assert!(!exists(&name));
    }

    #[test]
    fn only_the_first_one_claims_a_mutex_until_it_lets_go() {
        let name = format!("fuyu-test-claim-{}", std::process::id());
        let first = claim(&name).expect("claim the mutex");
        assert!(claim(&name).is_none());
        assert!(exists(&name));
        drop(first);
        assert!(claim(&name).is_some());
    }
}
