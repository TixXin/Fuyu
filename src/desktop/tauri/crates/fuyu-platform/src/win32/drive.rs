use std::path::PathBuf;

use windows::{
    core::HSTRING,
    Win32::Storage::FileSystem::{GetDriveTypeW, QueryDosDeviceW},
};

const DRIVE_REMOTE: u32 = 4;

pub fn is_remote(root: &str) -> bool {
    unsafe { GetDriveTypeW(&HSTRING::from(root)) == DRIVE_REMOTE }
}

pub fn substituted(letter: char) -> Option<PathBuf> {
    let mut target = [0u16; 1024];
    let length = unsafe { QueryDosDeviceW(&HSTRING::from(format!("{letter}:")), Some(&mut target)) } as usize;
    let end = target[..length.min(target.len())].iter().position(|unit| *unit == 0)?;
    let text = String::from_utf16_lossy(&target[..end]);
    text.strip_prefix(r"\??\").map(|rest| PathBuf::from(match rest.strip_prefix(r"UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => format!(r"{}\", rest.trim_end_matches('\\')),
    }))
}

#[cfg(test)]
mod tests {
    use super::{is_remote, substituted};

    #[test]
    fn the_system_drive_is_a_real_drive_on_this_computer() {
        let drive = std::env::var("SystemDrive").unwrap();
        assert!(!is_remote(&format!("{drive}\\")));
        assert!(!is_remote(&format!(r"\\?\{drive}\")));
        assert_eq!(substituted(drive.chars().next().unwrap()), None);
    }
}
