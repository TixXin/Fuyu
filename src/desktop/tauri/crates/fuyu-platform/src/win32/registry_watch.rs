use std::{sync::Arc, time::Duration};

use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        System::{
            Registry::{
                RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET,
                REG_NOTIFY_CHANGE_NAME, REG_NOTIFY_FILTER,
            },
            Threading::{CreateEventW, SetEvent, WaitForMultipleObjects},
        },
    },
};

const DEEP: REG_NOTIFY_FILTER = REG_NOTIFY_FILTER(REG_NOTIFY_CHANGE_LAST_SET.0 | REG_NOTIFY_CHANGE_NAME.0);
const RETRY_PAUSE: Duration = Duration::from_millis(500);

pub struct Wake(HANDLE);

unsafe impl Send for Wake {}
unsafe impl Sync for Wake {}

impl Wake {
    fn new() -> Option<Arc<Self>> {
        unsafe { CreateEventW(None, false, false, None) }.ok().map(|handle| Arc::new(Self(handle)))
    }

    pub fn signal(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }
}

impl Drop for Wake {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Watch {
    spec: usize,
    key: HKEY,
    event: HANDLE,
    fallback: bool,
}

impl Watch {
    fn rearm(&self) -> bool {
        let (subtree, filter) = if self.fallback { (false, REG_NOTIFY_CHANGE_NAME) } else { (true, DEEP) };
        unsafe { RegNotifyChangeKeyValue(self.key, subtree, filter, Some(self.event), true) }.is_ok()
    }

    fn close(&self) {
        let _ = unsafe { RegCloseKey(self.key) };
        let _ = unsafe { CloseHandle(self.event) };
    }
}

pub struct RegistryWatch {
    root: HKEY,
    subkeys: Vec<String>,
    wake: Arc<Wake>,
    watches: Vec<Watch>,
}

fn open_key(root: HKEY, path: &str) -> Option<HKEY> {
    let mut key = HKEY::default();
    let path = HSTRING::from(path);
    unsafe { RegOpenKeyExW(root, &path, None, KEY_NOTIFY, &mut key) }.is_ok().then_some(key)
}

fn open_watch(root: HKEY, subkey: &str, spec: usize) -> Option<Watch> {
    let event = unsafe { CreateEventW(None, false, false, None) }.ok()?;
    let candidates = [Some((subkey, false)), subkey.rsplit_once('\\').map(|(parent, _)| (parent, true))];
    for (path, fallback) in candidates.into_iter().flatten() {
        let Some(key) = open_key(root, path) else { continue };
        let watch = Watch { spec, key, event, fallback };
        if watch.rearm() {
            return Some(watch);
        }
        let _ = unsafe { RegCloseKey(key) };
    }
    let _ = unsafe { CloseHandle(event) };
    None
}

impl RegistryWatch {
    pub fn open(root: HKEY, subkeys: &[&str]) -> Option<Self> {
        let wake = Wake::new()?;
        let watches: Vec<Watch> =
            subkeys.iter().enumerate().filter_map(|(spec, subkey)| open_watch(root, subkey, spec)).collect();
        if watches.is_empty() {
            return None;
        }
        Some(Self { root, subkeys: subkeys.iter().map(|subkey| (*subkey).to_string()).collect(), wake, watches })
    }

    pub fn waker(&self) -> Arc<Wake> {
        self.wake.clone()
    }

    pub fn wait(&mut self, timeout: Duration) {
        let mut handles = vec![self.wake.0];
        handles.extend(self.watches.iter().map(|watch| watch.event));
        let millis = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
        let result = unsafe { WaitForMultipleObjects(&handles, false, millis) };
        let index = result.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if index == 0 || index >= handles.len() {
            return;
        }
        let fired = index - 1;
        if self.watches[fired].fallback {
            let spec = self.watches[fired].spec;
            if let Some(next) = open_watch(self.root, &self.subkeys[spec], spec) {
                self.watches[fired].close();
                self.watches[fired] = next;
                return;
            }
        }
        if !self.watches[fired].rearm() {
            std::thread::sleep(RETRY_PAUSE);
        }
    }
}

impl Drop for RegistryWatch {
    fn drop(&mut self) {
        for watch in &self.watches {
            watch.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{os::windows::process::CommandExt, time::Instant};

    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    use super::*;

    #[test]
    fn a_wake_ends_the_wait_at_once() {
        let mut watch = RegistryWatch::open(HKEY_CURRENT_USER, &[r"Software\Microsoft"]).expect("key exists");
        watch.waker().signal();
        let started = Instant::now();
        watch.wait(Duration::from_secs(10));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_missing_key_is_not_watched_when_no_parent_exists_either() {
        assert!(RegistryWatch::open(HKEY_CURRENT_USER, &[r"FuyuNoSuchRoot\Child"]).is_none());
    }

    fn reg_add(value: &str) {
        let _ = std::process::Command::new("reg")
            .args(["add", r"HKCU\Software\FuyuRegWatchTest\Deep", "/v", "x", "/d", value, "/f"])
            .creation_flags(0x0800_0000)
            .status();
    }

    #[test]
    fn a_value_written_below_the_watched_key_ends_the_wait_before_the_timeout() {
        reg_add("0");
        let mut watch = RegistryWatch::open(HKEY_CURRENT_USER, &[r"Software\FuyuRegWatchTest"]).expect("key exists");
        let writer = std::thread::spawn(|| reg_add("1"));
        let started = Instant::now();
        watch.wait(Duration::from_secs(20));
        let waited = started.elapsed();
        writer.join().unwrap();
        let _ = std::process::Command::new("reg").args(["delete", r"HKCU\Software\FuyuRegWatchTest", "/f"]).status();
        assert!(waited < Duration::from_secs(10), "waited {waited:?}");
    }
}
