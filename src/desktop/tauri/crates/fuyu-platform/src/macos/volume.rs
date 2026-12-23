use std::{
    ffi::{CStr, CString, OsStr},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use objc2_foundation::NSString;

pub fn comparable(path: &Path) -> PathBuf {
    let lower = path.to_string_lossy().to_lowercase();
    PathBuf::from(NSString::from_str(&lower).precomposedStringWithCanonicalMapping().to_string())
}

pub struct Mount {
    pub at: PathBuf,
    pub local: bool,
}

pub fn mounts() -> Vec<Mount> {
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    let room = usize::try_from(count).unwrap_or(0) + 8;
    let mut table: Vec<libc::statfs> = vec![unsafe { std::mem::zeroed() }; room];
    let bytes = i32::try_from(room * size_of::<libc::statfs>()).unwrap_or(0);
    let filled = unsafe { libc::getfsstat(table.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
    table.truncate(usize::try_from(filled).unwrap_or(0));
    table
        .iter()
        .map(|info| Mount {
            at: PathBuf::from(OsStr::from_bytes(unsafe { CStr::from_ptr(info.f_mntonname.as_ptr()) }.to_bytes())),
            local: info.f_flags & (libc::MNT_LOCAL as u32) != 0,
        })
        .collect()
}

fn stat(path: &Path) -> Option<libc::statfs> {
    let raw = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut info: libc::statfs = unsafe { std::mem::zeroed() };
    let status = unsafe { libc::statfs(raw.as_ptr(), &mut info) };
    (status == 0).then_some(info)
}

pub fn is_local(path: &Path) -> Option<bool> {
    Some(stat(path)?.f_flags & (libc::MNT_LOCAL as u32) != 0)
}

pub fn free_bytes(folder: &Path) -> Option<u64> {
    let info = stat(folder)?;
    Some(info.f_bavail.saturating_mul(u64::from(info.f_bsize)))
}

#[cfg(test)]
mod tests {
    use super::{comparable, is_local, mounts};
    use std::path::Path;

    #[test]
    fn one_name_compares_the_same_however_its_accents_are_stored() {
        assert_eq!(comparable(Path::new("/Volumes/CAFE\u{301}")), comparable(Path::new("/Volumes/Caf\u{e9}")));
        assert_ne!(comparable(Path::new("/Volumes/Cafe")), comparable(Path::new("/Volumes/Caf\u{e9}")));
    }

    #[test]
    fn the_mount_table_lists_the_boot_volume_as_local() {
        assert!(mounts().iter().any(|mount| mount.at == Path::new("/") && mount.local));
    }

    #[test]
    fn boot_volume_and_temp_dir_are_local_and_missing_paths_are_unknown() {
        assert_eq!(is_local(Path::new("/")), Some(true));
        assert_eq!(is_local(&std::env::temp_dir()), Some(true));
        assert_eq!(is_local(Path::new("/definitely/not/here/fuyu")), None);
        assert_eq!(is_local(Path::new("bad\0path")), None);
    }
}
