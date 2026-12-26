use std::{path::Path, sync::Arc, time::Duration};

use app_system_base::{Error, Result};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Storage::FileSystem::{
            FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
            FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FindCloseChangeNotification,
            FindFirstChangeNotificationW, FindNextChangeNotification,
        },
        System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject},
    },
    core::HSTRING,
};

use crate::fs::watch::Woke;

struct Event(HANDLE);

unsafe impl Send for Event {}
unsafe impl Sync for Event {}

impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[derive(Clone)]
pub struct Stop(Arc<Event>);

impl Stop {
    pub fn new() -> Result<Self> {
        let event = unsafe { CreateEventW(None, true, false, None) }
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok(Self(Arc::new(Event(event))))
    }

    pub fn is_set(&self) -> bool {
        self.within(Duration::ZERO)
    }

    fn within(&self, pause: Duration) -> bool {
        unsafe { WaitForSingleObject(self.0.0, millis(pause)) == WAIT_OBJECT_0 }
    }

    pub fn set(&self) {
        let _ = unsafe { SetEvent(self.0.0) };
    }
}

struct Notify(HANDLE);

unsafe impl Send for Notify {}

impl Drop for Notify {
    fn drop(&mut self) {
        let _ = unsafe { FindCloseChangeNotification(self.0) };
    }
}

pub struct Ears {
    notify: Option<Notify>,
    stop: Stop,
}

impl Ears {
    pub fn open(root: &Path, recursive: bool, stop: &Stop) -> Self {
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_LAST_WRITE
            | FILE_NOTIFY_CHANGE_SIZE;
        let path = HSTRING::from(root.as_os_str());
        let notify = unsafe { FindFirstChangeNotificationW(&path, recursive, filter) };
        Self {
            notify: notify.ok().map(Notify),
            stop: stop.clone(),
        }
    }

    #[cfg(test)]
    pub fn deaf(stop: &Stop) -> Self {
        Self {
            notify: None,
            stop: stop.clone(),
        }
    }

    pub fn stopped_within(&self, pause: Duration) -> bool {
        self.stop.within(pause)
    }

    pub fn wait(&mut self, timeout: Duration) -> Woke {
        let mut handles = vec![self.stop.0.0];
        handles.extend(self.notify.as_ref().map(|notify| notify.0));
        let millis = millis(timeout);
        let woke = unsafe { WaitForMultipleObjects(&handles, false, millis) };
        if woke == WAIT_TIMEOUT {
            return Woke::Quiet;
        }
        if woke.0 != WAIT_OBJECT_0.0 + 1 {
            return Woke::Stopped;
        }
        let armed = self
            .notify
            .as_ref()
            .is_some_and(|notify| unsafe { FindNextChangeNotification(notify.0) }.is_ok());
        if !armed {
            self.notify = None;
        }
        Woke::Changed
    }
}

fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX - 1)
}
