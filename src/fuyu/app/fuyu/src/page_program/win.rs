use std::{io, os::windows::ffi::OsStrExt, path::Path};

use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        Security::Isolation::DeleteAppContainerProfile,
        System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW},
    },
    core::{HSTRING, PWSTR, w},
};

use crate::places;

const KNOWN: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Mappings";
const LONGEST: usize = 256;

fn prefix() -> String {
    format!("{}.page.", places::NAME)
}

pub fn fence_of(folder: &Path, plugin: &str) -> HSTRING {
    let kept_in = folder.parent().unwrap_or(folder).as_os_str().encode_wide();
    let stamp = kept_in.chain([0]).chain(plugin.encode_utf16()).fold(0xcbf2_9ce4_8422_2325_u64, |sum, unit| (sum ^ u64::from(unit)).wrapping_mul(0x0100_0000_01b3));
    HSTRING::from(format!("{}{stamp:016x}", prefix()))
}

fn name_at(key: HKEY, at: u32) -> Option<String> {
    let mut sid = [0u16; LONGEST];
    let mut length = sid.len() as u32;
    let found = unsafe { RegEnumKeyExW(key, at, Some(PWSTR(sid.as_mut_ptr())), &mut length, None, None, None, None) };
    if found != ERROR_SUCCESS {
        return None;
    }
    let sid = HSTRING::from_wide(&sid[..length as usize]);
    let mut name = [0u16; LONGEST];
    let mut size = size_of_val(&name) as u32;
    let read = unsafe { RegGetValueW(key, &sid, w!("Moniker"), RRF_RT_REG_SZ, None, Some(name.as_mut_ptr().cast()), Some(&mut size)) };
    let name = if read == ERROR_SUCCESS { String::from_utf16_lossy(&name[..size as usize / 2]) } else { String::new() };
    Some(name.trim_end_matches('\0').to_owned())
}

pub fn left() -> Vec<String> {
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(KNOWN), None, KEY_READ, &mut key) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let prefix = prefix();
    let names = (0..).map_while(|at| name_at(key, at)).filter(|name| name.starts_with(&prefix)).collect();
    _ = unsafe { RegCloseKey(key) };
    names
}

pub fn take_down(name: &HSTRING) -> io::Result<()> {
    Ok(unsafe { DeleteAppContainerProfile(name) }?)
}

pub fn take_down_all() -> Vec<String> {
    let failed = left().into_iter().filter_map(|name| take_down(&HSTRING::from(&name)).err().map(|error| format!("{name}: {error}")));
    failed.inspect(|why| log::info!("the fence of a page stays: {why}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fence_belongs_to_this_edition_and_one_plugin_whatever_its_version() {
        let fence = |folder: &str, plugin: &str| fence_of(Path::new(folder), plugin);
        let one = fence(r"C:\a\@me\board\1.0.0-1", "@me/board");
        assert_eq!(one, fence(r"C:\a\@me\board\1.0.1-2", "@me/board"));
        assert_ne!(one, fence(r"C:\b\@me\board\1.0.0-1", "@me/board"));
        assert_ne!(one, fence(r"C:\a\@me\board\1.0.0-1", "@me/other"));
        assert!(one.to_string().starts_with(&prefix()) && one.len() <= 64);
    }
}
