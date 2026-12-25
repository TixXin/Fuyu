use std::path::{Component, Path, Prefix};

use windows::{
    Win32::{Storage::FileSystem::GetDriveTypeW, System::WindowsProgramming::DRIVE_REMOTE},
    core::HSTRING,
};

pub(in crate::fs) fn network_places() -> impl Fn(&Path) -> bool + Send + Sync + 'static {
    |path| on_network(path, &drive_is_remote)
}

fn on_network(path: &Path, remote_drive: &dyn Fn(char) -> bool) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    match prefix.kind() {
        Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
        Prefix::DeviceNS(name) => name.eq_ignore_ascii_case("unc"),
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => remote_drive(char::from(letter)),
        Prefix::Verbatim(_) => false,
    }
}

fn drive_is_remote(letter: char) -> bool {
    let root = HSTRING::from(format!(r"{letter}:\"));
    unsafe { GetDriveTypeW(&root) == DRIVE_REMOTE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_and_mapped_drives_are_network_places() {
        let mapped = |letter: char| letter == 'Z';
        for (path, expected) in [
            (r"\\server\share\a.exe", true),
            (r"\\?\UNC\server\share\a.exe", true),
            (r"\\.\UNC\server\share\a.exe", true),
            (r"Z:\a.exe", true),
            (r"\\?\Z:\a.exe", true),
            (r"C:\a.exe", false),
            (r"\\.\pipe\a", false),
        ] {
            assert_eq!(on_network(Path::new(path), &mapped), expected, "{path}");
        }
    }
}
