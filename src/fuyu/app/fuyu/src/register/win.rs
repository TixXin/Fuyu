use std::io;

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
        System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW},
        UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify},
    },
    core::HSTRING,
};

use super::Classes;

pub struct CurrentUser;

fn check(status: WIN32_ERROR) -> io::Result<()> {
    if status == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(status.0.cast_signed())) }
}

fn check_gone(status: WIN32_ERROR) -> io::Result<()> {
    if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND { Ok(()) } else { check(status) }
}

impl Classes for CurrentUser {
    fn read(&self, key: &str, name: &str) -> Option<String> {
        let (key, name) = (HSTRING::from(key), HSTRING::from(name));
        let mut units = vec![0_u16; 2048];
        let mut bytes = u32::try_from(units.len() * 2).ok()?;
        let into = Some(units.as_mut_ptr().cast());
        check(unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, into, Some(&mut bytes)) }).ok()?;
        units.truncate(bytes as usize / 2);
        Some(String::from_utf16_lossy(&units).trim_end_matches('\0').to_owned())
    }

    fn write(&self, key: &str, name: &str, value: &str) -> io::Result<()> {
        let (key, name) = (HSTRING::from(key), HSTRING::from(name));
        let wide: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
        let bytes = u32::try_from(wide.len() * 2).map_err(io::Error::other)?;
        check(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(wide.as_ptr().cast()), bytes) })
    }

    fn remove_value(&self, key: &str, name: &str) -> io::Result<()> {
        check_gone(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name)) })
    }

    fn remove_key(&self, key: &str) -> io::Result<()> {
        check_gone(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) })
    }

    fn announce(&self) {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
    }
}
