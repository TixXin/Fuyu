use std::{collections::HashSet, sync::OnceLock};

use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW},
    },
    core::{HSTRING, PWSTR},
};

use crate::rules::browsers::{is_browser as is_one, registered};

const LISTS: [(HKEY, &str); 3] = [
    (HKEY_LOCAL_MACHINE, r"SOFTWARE\Clients\StartMenuInternet"),
    (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Clients\StartMenuInternet"),
    (HKEY_CURRENT_USER, r"SOFTWARE\Clients\StartMenuInternet"),
];
const LONGEST_NAME: usize = 256;
const LONGEST_COMMAND: usize = 2_048;

fn names(root: HKEY, list: &str) -> Vec<String> {
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(root, &HSTRING::from(list), None, KEY_READ, &mut key) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let read = |at: u32| {
        let mut name = [0u16; LONGEST_NAME];
        let mut length = name.len() as u32;
        let found = unsafe { RegEnumKeyExW(key, at, Some(PWSTR(name.as_mut_ptr())), &mut length, None, None, None, None) };
        (found == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&name[..length as usize]))
    };
    let names = (0..).map_while(read).collect();
    _ = unsafe { RegCloseKey(key) };
    names
}

fn command(root: HKEY, list: &str, name: &str) -> Option<String> {
    let key = HSTRING::from(format!(r"{list}\{name}\shell\open\command"));
    let mut text = [0u16; LONGEST_COMMAND];
    let mut size = size_of_val(&text) as u32;
    let read = unsafe { RegGetValueW(root, &key, None, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size)) };
    (read == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&text[..size as usize / 2]).trim_end_matches('\0').to_owned())
}

fn installed() -> HashSet<String> {
    let commands = LISTS.iter().flat_map(|(root, list)| names(*root, list).into_iter().filter_map(|name| command(*root, list, &name)));
    commands.filter_map(|command| registered(&command)).collect()
}

pub(super) fn is_browser(path: &str) -> bool {
    static INSTALLED: OnceLock<HashSet<String>> = OnceLock::new();
    is_one(path, INSTALLED.get_or_init(installed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browsers_of_this_computer_are_read_as_file_names() {
        for name in installed() {
            assert!(name.ends_with(".exe") && !name.contains(['\\', '"']), "{name}");
            assert!(is_browser(&name));
        }
        assert!(command(HKEY_LOCAL_MACHINE, LISTS[0].1, "no such browser").is_none());
        assert!(names(HKEY_LOCAL_MACHINE, r"SOFTWARE\No such list").is_empty());
    }
}
