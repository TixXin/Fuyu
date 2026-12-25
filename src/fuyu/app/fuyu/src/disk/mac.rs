use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt, path::Path};

use app_market::moving::Disk;

pub fn kind(folder: &Path) -> Disk {
    let Ok(path) = CString::new(folder.as_os_str().as_bytes()) else {
        return Disk::Fixed;
    };
    let mut found = MaybeUninit::<libc::statfs>::uninit();
    if unsafe { libc::statfs(path.as_ptr(), found.as_mut_ptr()) } != 0 {
        return Disk::Fixed;
    }
    let found = unsafe { found.assume_init() };
    if found.f_flags & (libc::MNT_LOCAL as u32) == 0 {
        Disk::Network
    } else if folder.starts_with("/Volumes") {
        Disk::Removable
    } else {
        Disk::Fixed
    }
}
