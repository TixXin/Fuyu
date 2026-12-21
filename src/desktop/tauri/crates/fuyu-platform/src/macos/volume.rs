use std::{ffi::CString, os::unix::ffi::OsStrExt, path::Path};

pub fn is_local(path: &Path) -> Option<bool> {
    let raw = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut info: libc::statfs = unsafe { std::mem::zeroed() };
    let status = unsafe { libc::statfs(raw.as_ptr(), &mut info) };
    if status != 0 {
        return None;
    }
    Some(info.f_flags & (libc::MNT_LOCAL as u32) != 0)
}

#[cfg(test)]
mod tests {
    use super::is_local;
    use std::path::Path;

    #[test]
    fn boot_volume_and_temp_dir_are_local_and_missing_paths_are_unknown() {
        assert_eq!(is_local(Path::new("/")), Some(true));
        assert_eq!(is_local(&std::env::temp_dir()), Some(true));
        assert_eq!(is_local(Path::new("/definitely/not/here/fuyu")), None);
        assert_eq!(is_local(Path::new("bad\0path")), None);
    }
}
