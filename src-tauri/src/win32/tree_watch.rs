use std::path::Path;

use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Storage::FileSystem::{
            FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
            FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
        },
        System::Threading::WaitForSingleObject,
    },
};

pub(crate) struct TreeWatch(HANDLE);

unsafe impl Send for TreeWatch {}

impl TreeWatch {
    pub(crate) fn new(root: &Path) -> Option<Self> {
        if !root.is_dir() {
            return None;
        }
        let path = HSTRING::from(root.as_os_str());
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME;
        unsafe { FindFirstChangeNotificationW(&path, true, filter) }.ok().map(Self)
    }

    pub(crate) fn take_changed(&mut self) -> Option<bool> {
        let waited = unsafe { WaitForSingleObject(self.0, 0) };
        if waited == WAIT_TIMEOUT {
            return Some(false);
        }
        if waited != WAIT_OBJECT_0 {
            return None;
        }
        unsafe { FindNextChangeNotification(self.0) }.ok()?;
        Some(true)
    }
}

impl Drop for TreeWatch {
    fn drop(&mut self) {
        let _ = unsafe { FindCloseChangeNotification(self.0) };
    }
}
