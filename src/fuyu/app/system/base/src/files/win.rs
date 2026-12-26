use std::{
    ffi::OsString,
    fs::File,
    io,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, RawHandle},
    },
    path::{Path, PathBuf},
};

use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_NAME_NORMALIZED, GetFileInformationByHandle,
        GetFinalPathNameByHandleW,
    },
};

use super::Identity;

const LONGEST_PATH: usize = 32_768;

pub fn identity(path: &Path) -> io::Result<Identity> {
    let file = File::open(path)?;
    of(HANDLE(file.as_raw_handle()))
}

pub fn opened(handle: RawHandle) -> io::Result<(PathBuf, Identity)> {
    let handle = HANDLE(handle);
    let mut name = vec![0u16; LONGEST_PATH];
    let length = unsafe { GetFinalPathNameByHandleW(handle, &mut name, FILE_NAME_NORMALIZED) };
    let length = length as usize;
    if length == 0 || length >= name.len() {
        return Err(io::Error::last_os_error());
    }
    let path = PathBuf::from(OsString::from_wide(&name[..length]));
    Ok((path, of(handle)?))
}

fn of(handle: HANDLE) -> io::Result<Identity> {
    let mut found = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(handle, &mut found) }.map_err(io::Error::other)?;
    Ok(Identity {
        volume: found.dwVolumeSerialNumber.into(),
        file: u64::from(found.nFileIndexHigh) << 32 | u64::from(found.nFileIndexLow),
        links: found.nNumberOfLinks.into(),
    })
}
