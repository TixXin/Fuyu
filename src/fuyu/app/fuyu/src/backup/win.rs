use std::{io, path::Path};

use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};

pub fn room(folder: &Path) -> io::Result<u64> {
    let mut free = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut free), None, None)? };
    Ok(free)
}
