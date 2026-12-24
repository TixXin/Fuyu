use std::{fs::File, io, os::windows::io::AsRawHandle, path::Path};

use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle},
};

use super::Identity;

pub fn identity(path: &Path) -> io::Result<Identity> {
    let file = File::open(path)?;
    let mut found = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut found) }
        .map_err(io::Error::other)?;
    Ok(Identity {
        volume: found.dwVolumeSerialNumber.into(),
        file: u64::from(found.nFileIndexHigh) << 32 | u64::from(found.nFileIndexLow),
        links: found.nNumberOfLinks.into(),
    })
}
