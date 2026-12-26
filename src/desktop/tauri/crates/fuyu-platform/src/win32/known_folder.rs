use std::path::{Path, PathBuf};
use windows::{
    core::{GUID, HSTRING},
    Win32::{
        Storage::FileSystem::GetShortPathNameW,
        System::{Com::CoTaskMemFree, SystemInformation::GetSystemDirectoryW},
        UI::Shell::{FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Videos, SHGetKnownFolderPath, KF_FLAG_DEFAULT},
    },
};

pub fn downloads() -> Option<PathBuf> {
    known_folder(&FOLDERID_Downloads)
}

pub fn pictures() -> Option<PathBuf> {
    known_folder(&FOLDERID_Pictures)
}

pub fn videos() -> Option<PathBuf> {
    known_folder(&FOLDERID_Videos)
}

pub fn system() -> Option<PathBuf> {
    let mut buffer = [0u16; 260];
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    (1..buffer.len()).contains(&length).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
}

pub fn short_name_of(path: &Path) -> Option<PathBuf> {
    let mut buffer = [0u16; 1024];
    let length = unsafe { GetShortPathNameW(&HSTRING::from(path), Some(&mut buffer)) } as usize;
    (1..buffer.len()).contains(&length).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    let text = unsafe { path.to_string() };
    unsafe { CoTaskMemFree(Some(path.0.cast())) };
    text.ok().filter(|text| !text.is_empty()).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::{downloads, pictures, system, videos};

    #[test]
    fn the_downloads_pictures_and_videos_folders_are_absolute_paths() {
        for path in [downloads().expect("Downloads"), pictures().expect("Pictures"), videos().expect("Videos")] {
            assert!(path.is_absolute(), "{path:?}");
        }
    }

    #[test]
    fn the_system_folder_holds_the_command_shell() {
        assert!(system().expect("System32").join("cmd.exe").is_file());
    }
}
