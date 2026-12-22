use std::path::Path;

use windows::{core::HSTRING, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};

pub fn free_bytes(folder: &Path) -> Option<u64> {
    let mut free = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder.as_os_str()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

#[cfg(test)]
mod tests {
    use super::free_bytes;

    #[test]
    fn only_a_folder_that_exists_has_free_space() {
        let folder = std::env::temp_dir();
        assert!(free_bytes(&folder).is_some());
        assert_eq!(free_bytes(&folder.join("fuyu-no-such-folder").join("deeper")), None);
    }
}
