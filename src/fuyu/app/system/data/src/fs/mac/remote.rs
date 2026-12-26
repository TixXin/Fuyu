use std::{
    ffi::{CStr, OsStr},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use objc2_foundation::NSString;

const DATA_VOLUME: &str = "/system/volumes/data";
const AUTOMATIC: [&str; 2] = ["/net", "/network"];

struct Mount {
    at: PathBuf,
    local: bool,
}

impl Mount {
    fn new(at: &Path, local: bool) -> Self {
        let at = folded(at);
        Self { at, local }
    }
}

pub(in crate::fs) fn network_places() -> impl Fn(&Path) -> bool + Send + Sync + 'static {
    let mounts = mounts();
    move |path| on_network_mount(path, &mounts)
}

pub(in crate::fs) fn link(place: &Path) -> Option<PathBuf> {
    std::fs::read_link(place).ok()
}

pub(in crate::fs) fn shortcut_targets(_path: &Path) -> Vec<PathBuf> {
    Vec::new()
}

fn folded(path: &Path) -> PathBuf {
    let lower = NSString::from_str(&path.to_string_lossy().to_lowercase());
    let lower = PathBuf::from(lower.precomposedStringWithCanonicalMapping().to_string());
    match lower.strip_prefix(DATA_VOLUME) {
        Ok(rest) if !rest.as_os_str().is_empty() => Path::new("/").join(rest),
        _ => lower,
    }
}

fn on_network_mount(path: &Path, mounts: &[Mount]) -> bool {
    let path = folded(path);
    if AUTOMATIC.iter().any(|place| path.starts_with(place)) {
        return true;
    }
    let nearest = mounts
        .iter()
        .filter(|mount| path.starts_with(&mount.at))
        .max_by_key(|mount| mount.at.components().count());
    nearest.map_or(path.is_absolute(), |mount| !mount.local)
}

fn mounts() -> Vec<Mount> {
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    let room = usize::try_from(count).unwrap_or(0) + 8;
    let mut table: Vec<libc::statfs> = vec![unsafe { std::mem::zeroed() }; room];
    let bytes = i32::try_from(room * size_of::<libc::statfs>()).unwrap_or(0);
    let filled = unsafe { libc::getfsstat(table.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
    table.truncate(usize::try_from(filled).unwrap_or(0));
    table
        .iter()
        .map(|info| {
            let name = unsafe { CStr::from_ptr(info.f_mntonname.as_ptr()) };
            let local = info.f_flags & (libc::MNT_LOCAL as u32) != 0;
            Mount::new(Path::new(OsStr::from_bytes(name.to_bytes())), local)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mounted_share_is_a_network_place_and_an_external_disk_is_not() {
        let mounts = [
            ("/", true),
            ("/System/Volumes/Data", true),
            ("/Volumes/USB", true),
            ("/Volumes/Team", false),
            ("/Users/me/mnt", false),
            ("/Users/me/Caf\u{e9}", false),
            ("/System/Volumes/Data/home", false),
        ]
        .map(|(at, local)| Mount::new(Path::new(at), local));
        for (path, expected) in [
            ("/Volumes/Team/Tool.app", true),
            ("/volumes/team/Tool.app", true),
            ("/System/Volumes/Data/Volumes/Team/Tool.app", true),
            ("/Users/me/Cafe\u{301}/Tool.app", true),
            ("/Users/me/mnt/Tool.app", true),
            ("/home/x/Tool.app", true),
            ("/net/server/Tool.app", true),
            ("/Volumes/USB/Tool.app", false),
            ("/Volumes/Teamwork/Tool.app", false),
            ("/Applications/Tool.app", false),
            ("/Network.app", false),
        ] {
            assert_eq!(
                on_network_mount(Path::new(path), &mounts),
                expected,
                "{path}"
            );
        }
    }

    #[test]
    fn the_disk_the_system_starts_from_is_not_a_network_place() {
        let network = network_places();
        assert!(!network(Path::new("/")));
        assert!(!network(Path::new("/System/Applications/Calculator.app")));
    }
}
