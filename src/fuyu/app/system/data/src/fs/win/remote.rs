use std::{
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf, Prefix},
};

use windows::{
    Win32::{
        Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar},
        Storage::FileSystem::{GetDriveTypeW, QueryDosDeviceW},
        System::WindowsProgramming::DRIVE_REMOTE,
    },
    core::HSTRING,
};

use crate::fs::{leads::is_shortcut, shortcut};

const MAX_SHORTCUT: u64 = 1 << 20;

pub(in crate::fs) fn network_places() -> impl Fn(&Path) -> bool + Send + Sync + 'static {
    |path: &Path| on_network(path, &root_is_remote)
}

pub(in crate::fs) fn link(place: &Path) -> Option<PathBuf> {
    if place.parent().is_some() {
        return std::fs::read_link(place).ok();
    }
    let Some(Component::Prefix(prefix)) = place.components().next() else {
        return None;
    };
    match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => substituted(char::from(letter)),
        _ => None,
    }
}

pub(in crate::fs) fn shortcut_targets(path: &Path) -> Vec<PathBuf> {
    if !is_shortcut(path) {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|file| file.take(MAX_SHORTCUT).read_to_end(&mut bytes));
    match read {
        Ok(_) => shortcut::targets(&bytes),
        Err(_) => Vec::new(),
    }
}

pub(in crate::fs) fn ansi(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let needed = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, None) };
    let mut wide = vec![0u16; usize::try_from(needed).ok().filter(|length| *length > 0)?];
    let written = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, Some(&mut wide)) };
    let written = usize::try_from(written).ok().filter(|length| *length > 0)?;
    Some(String::from_utf16_lossy(&wide[..written.min(wide.len())]))
}

fn on_network(path: &Path, remote_root: &dyn Fn(&str) -> bool) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let root = format!(r"{}\", prefix.as_os_str().to_string_lossy());
    match prefix.kind() {
        Prefix::Disk(_) | Prefix::VerbatimDisk(_) => remote_root(&root),
        Prefix::Verbatim(name)
            if name
                .to_string_lossy()
                .to_ascii_lowercase()
                .starts_with("volume{") =>
        {
            remote_root(&root)
        }
        Prefix::DeviceNS(name) => !name.eq_ignore_ascii_case("pipe"),
        _ => true,
    }
}

fn root_is_remote(root: &str) -> bool {
    unsafe { GetDriveTypeW(&HSTRING::from(root)) == DRIVE_REMOTE }
}

fn substituted(letter: char) -> Option<PathBuf> {
    let mut target = [0u16; 1024];
    let name = HSTRING::from(format!("{letter}:"));
    let length = unsafe { QueryDosDeviceW(&name, Some(&mut target)) } as usize;
    let end = target[..length.min(target.len())]
        .iter()
        .position(|unit| *unit == 0)?;
    let text = String::from_utf16_lossy(&target[..end]);
    let rest = text.strip_prefix(r"\??\")?;
    Some(PathBuf::from(match rest.strip_prefix(r"UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => format!(r"{}\", rest.trim_end_matches('\\')),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_and_mapped_drives_are_network_places() {
        let mapped = |root: &str| root == r"Z:\" || root == r"\\?\Z:\";
        for (path, expected) in [
            (r"\\server\share\a.exe", true),
            (r"\\?\UNC\server\share\a.exe", true),
            (r"\\.\UNC\server\share\a.exe", true),
            (r"\\?\GLOBALROOT\Device\Mup\server\share\a.exe", true),
            (r"\\.\Z:\a.exe", true),
            (r"Z:\a.exe", true),
            (r"\\?\Z:\a.exe", true),
            (r"C:\a.exe", false),
            (r"\\?\C:\a.exe", false),
            (
                r"\\?\Volume{00000000-0000-0000-0000-000000000000}\a.exe",
                false,
            ),
            (r"\\.\pipe\a", false),
        ] {
            assert_eq!(on_network(Path::new(path), &mapped), expected, "{path}");
        }
    }

    #[test]
    fn the_system_drive_is_a_real_drive_on_this_computer() {
        let drive = std::env::var("SystemDrive").unwrap();
        assert!(!network_places()(Path::new(&format!(r"{drive}\a.exe"))));
        assert_eq!(link(Path::new(&format!(r"{drive}\"))), None);
        assert_eq!(ansi(br"C:\a.exe").as_deref(), Some(r"C:\a.exe"));
    }
}
