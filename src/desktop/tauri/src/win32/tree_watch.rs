use std::path::Path;

use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Storage::FileSystem::{
            FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
            FILE_NOTIFY_CHANGE, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        },
        System::Threading::{WaitForSingleObject, INFINITE},
    },
};

pub(crate) struct TreeWatch(HANDLE);

unsafe impl Send for TreeWatch {}

impl TreeWatch {
    pub(crate) fn new(root: &Path) -> Option<Self> {
        Self::open(root, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME)
    }

    pub(crate) fn with_writes(root: &Path) -> Option<Self> {
        Self::open(root, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE)
    }

    fn open(root: &Path, filter: FILE_NOTIFY_CHANGE) -> Option<Self> {
        if !root.is_dir() {
            return None;
        }
        let path = HSTRING::from(root.as_os_str());
        unsafe { FindFirstChangeNotificationW(&path, true, filter) }.ok().map(Self)
    }

    pub(crate) fn wait_changed(&mut self) -> Option<()> {
        if unsafe { WaitForSingleObject(self.0, INFINITE) } != WAIT_OBJECT_0 {
            return None;
        }
        unsafe { FindNextChangeNotification(self.0) }.ok()?;
        Some(())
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

#[cfg(test)]
mod tests {
    use std::{fs, sync::mpsc, time::Duration};

    use super::TreeWatch;

    #[test]
    fn rewriting_a_file_wakes_a_watch_that_follows_writes() {
        let root = std::env::temp_dir().join(format!("fuyu-tree-watch-writes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("cache")).unwrap();
        let file = root.join("cache").join("TranscodedWallpaper");
        fs::write(&file, "a").unwrap();
        let mut watch = TreeWatch::with_writes(&root).expect("watch the folder");
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || sender.send(watch.wait_changed()));
        std::thread::sleep(Duration::from_millis(100));
        fs::write(&file, "bb").unwrap();
        assert_eq!(receiver.recv_timeout(Duration::from_secs(5)).expect("no change reported"), Some(()));
        fs::remove_dir_all(&root).ok();
    }
}
