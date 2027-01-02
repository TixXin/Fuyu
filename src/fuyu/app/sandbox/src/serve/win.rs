use std::{
    fs::{File, OpenOptions},
    io::{Error, Result as IoResult},
    mem,
    os::windows::{
        ffi::OsStringExt,
        fs::{FileTypeExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    ptr,
};

use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom},
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_ID_INFO, FileIdInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
        GetFinalPathNameByHandleW,
    },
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    volume: u64,
    file: [u8; 16],
}

fn checked(done: i32) -> IoResult<()> {
    if done == 0 {
        Err(Error::last_os_error())
    } else {
        Ok(())
    }
}

fn identity_with(place: &Path, flags: u32) -> IoResult<Identity> {
    let file = OpenOptions::new()
        .access_mode(0)
        .custom_flags(flags)
        .open(place)?;
    let mut found = FILE_ID_INFO::default();
    let size = mem::size_of::<FILE_ID_INFO>() as u32;
    let into = ptr::from_mut(&mut found).cast();
    let full = checked(unsafe {
        GetFileInformationByHandleEx(file.as_raw_handle(), FileIdInfo, into, size)
    });
    if full.is_ok() {
        return Ok(Identity {
            volume: found.VolumeSerialNumber,
            file: found.FileId.Identifier,
        });
    }
    let mut found = BY_HANDLE_FILE_INFORMATION::default();
    checked(unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut found) })?;
    let index = u128::from(found.nFileIndexHigh) << 32 | u128::from(found.nFileIndexLow);
    Ok(Identity {
        volume: found.dwVolumeSerialNumber.into(),
        file: index.to_le_bytes(),
    })
}

pub fn identity(place: &Path) -> IoResult<Identity> {
    identity_with(
        place,
        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
    )
}

pub fn target_identity(place: &Path) -> IoResult<Identity> {
    identity_with(place, FILE_FLAG_BACKUP_SEMANTICS)
}

pub fn is_link(place: &Path) -> bool {
    std::fs::symlink_metadata(place)
        .is_ok_and(|meta| meta.file_type().is_symlink() || meta.file_type().is_symlink_dir())
}

pub fn place_of(file: &File) -> IoResult<PathBuf> {
    let mut name = vec![0u16; 32 << 10];
    let room = name.len() as u32;
    let length =
        unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), name.as_mut_ptr(), room, 0) };
    if length == 0 || length >= room {
        return Err(Error::last_os_error());
    }
    let name = std::ffi::OsString::from_wide(&name[..length as usize]);
    Ok(PathBuf::from(name))
}
