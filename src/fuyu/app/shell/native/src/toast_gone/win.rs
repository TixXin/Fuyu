use std::{io, marker::PhantomData};

use windows::{
    UI::Notifications::ToastNotificationManager,
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS},
        System::{
            Registry::{HKEY_CURRENT_USER, RegDeleteKeyW},
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
    },
    core::HSTRING,
};

use super::Store;

struct WinRtApartment {
    initialized: bool,
    _thread_bound: PhantomData<*const ()>,
}

impl WinRtApartment {
    fn multithreaded() -> Self {
        let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
        Self {
            initialized,
            _thread_bound: PhantomData,
        }
    }
}

impl Drop for WinRtApartment {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { RoUninitialize() };
        }
    }
}

pub(super) struct WindowsToastStore;

impl Store for WindowsToastStore {
    fn clear_history(&self, id: &str) {
        let _apartment = WinRtApartment::multithreaded();
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.ClearWithId(&HSTRING::from(id));
        }
    }

    fn delete_subkey(&self, root: &str, id: &str) -> io::Result<()> {
        delete_leaf_key(root, id)
    }
}

fn delete_leaf_key(root: &str, id: &str) -> io::Result<()> {
    let subkey = HSTRING::from(format!(r"{root}\{id}"));
    let status = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &subkey) };
    if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status.0.cast_signed()))
    }
}
