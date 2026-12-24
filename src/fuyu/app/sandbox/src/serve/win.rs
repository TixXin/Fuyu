use std::{io::Result as IoResult, os::windows::fs::FileTypeExt, path::Path, ptr};

use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
    System::{
        IO::CancelSynchronousIo,
        Threading::{GetCurrentThreadId, OpenThread, THREAD_TERMINATE},
    },
};

pub struct Thread(HANDLE);

unsafe impl Send for Thread {}

impl Thread {
    pub fn current() -> Option<Self> {
        let handle = unsafe { OpenThread(THREAD_TERMINATE, 0, GetCurrentThreadId()) };
        (!handle.is_null()).then_some(Self(handle))
    }

    pub fn interrupt(&self) {
        unsafe { CancelSynchronousIo(self.0) };
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub fn random(bytes: &mut [u8]) -> bool {
    let Ok(length) = u32::try_from(bytes.len()) else {
        return false;
    };
    unsafe {
        BCryptGenRandom(
            ptr::null_mut(),
            bytes.as_mut_ptr(),
            length,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        ) == 0
    }
}

pub fn unlink(place: &Path) -> IoResult<()> {
    let link_to_folder =
        std::fs::symlink_metadata(place).is_ok_and(|meta| meta.file_type().is_symlink_dir());
    if link_to_folder {
        std::fs::remove_dir(place)
    } else {
        std::fs::remove_file(place)
    }
}
