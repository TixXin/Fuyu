use std::io;

use windows::{
    Win32::{
        Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, ERROR_UNSUPPORTED_TYPE,
            WIN32_ERROR,
        },
        System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_NOEXPAND, RRF_RT_REG_BINARY, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
            RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
        },
    },
    core::HSTRING,
};

use super::{Key, Registry};

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub(super) struct WindowsRegistry {
    run_subkey: String,
    approved_subkey: String,
}

impl WindowsRegistry {
    pub(super) fn current_user() -> Self {
        Self {
            run_subkey: RUN_SUBKEY.to_owned(),
            approved_subkey: APPROVED_SUBKEY.to_owned(),
        }
    }

    #[cfg(test)]
    pub(super) fn under(root_subkey: &str) -> Self {
        Self {
            run_subkey: format!(r"{root_subkey}\Run"),
            approved_subkey: format!(r"{root_subkey}\StartupApproved\Run"),
        }
    }

    #[cfg(test)]
    pub(super) fn write_bytes(&self, key: Key, name: &str, value: &[u8]) -> io::Result<()> {
        use windows::Win32::System::Registry::REG_BINARY;

        let subkey = HSTRING::from(self.subkey(key));
        let value_name = HSTRING::from(name);
        let len = u32::try_from(value.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "registry value too large"))?;
        check(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &subkey,
                &value_name,
                REG_BINARY.0,
                Some(value.as_ptr().cast()),
                len,
            )
        })
    }

    #[cfg(test)]
    pub(super) fn delete_tree(root_subkey: &str) {
        use windows::Win32::System::Registry::RegDeleteTreeW;

        let subkey = HSTRING::from(root_subkey);
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &subkey) };
    }

    fn subkey(&self, key: Key) -> &str {
        match key {
            Key::Run => &self.run_subkey,
            Key::Approved => &self.approved_subkey,
        }
    }
}

impl Registry for WindowsRegistry {
    fn read_string(&self, key: Key, name: &str) -> io::Result<Option<String>> {
        let subkey = HSTRING::from(self.subkey(key));
        let value_name = HSTRING::from(name);
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        let mut bytes = 0u32;
        let query = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &subkey,
                &value_name,
                flags,
                None,
                None,
                Some(&mut bytes),
            )
        };
        if is_absent(query) {
            return Ok(None);
        }
        check(query)?;
        let mut units = vec![0u16; (bytes as usize).div_ceil(2)];
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &subkey,
                &value_name,
                flags,
                None,
                Some(units.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        if is_absent(read) {
            return Ok(None);
        }
        check(read)?;
        let len = (bytes as usize / 2).min(units.len());
        let text = String::from_utf16_lossy(&units[..len])
            .trim_end_matches('\0')
            .to_owned();
        Ok(Some(text))
    }

    fn read_bytes(&self, key: Key, name: &str) -> io::Result<Option<Vec<u8>>> {
        let subkey = HSTRING::from(self.subkey(key));
        let value_name = HSTRING::from(name);
        let mut bytes = 0u32;
        let query = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &subkey,
                &value_name,
                RRF_RT_REG_BINARY,
                None,
                None,
                Some(&mut bytes),
            )
        };
        if is_absent(query) {
            return Ok(None);
        }
        check(query)?;
        let mut data = vec![0u8; bytes as usize];
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &subkey,
                &value_name,
                RRF_RT_REG_BINARY,
                None,
                Some(data.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        if is_absent(read) {
            return Ok(None);
        }
        check(read)?;
        data.truncate(bytes as usize);
        Ok(Some(data))
    }

    fn write_string(&self, key: Key, name: &str, value: &str) -> io::Result<()> {
        let subkey = HSTRING::from(self.subkey(key));
        let value_name = HSTRING::from(name);
        let wide: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
        let len = u32::try_from(wide.len().saturating_mul(2))
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "registry value too large"))?;
        check(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &subkey,
                &value_name,
                REG_SZ.0,
                Some(wide.as_ptr().cast()),
                len,
            )
        })
    }

    fn delete(&self, key: Key, name: &str) -> io::Result<()> {
        let subkey = HSTRING::from(self.subkey(key));
        let value_name = HSTRING::from(name);
        let del = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &subkey, &value_name) };
        if del == ERROR_FILE_NOT_FOUND || del == ERROR_PATH_NOT_FOUND {
            return Ok(());
        }
        check(del)
    }
}

fn is_absent(error: WIN32_ERROR) -> bool {
    error == ERROR_FILE_NOT_FOUND
        || error == ERROR_PATH_NOT_FOUND
        || error == ERROR_UNSUPPORTED_TYPE
}

fn check(error: WIN32_ERROR) -> io::Result<()> {
    if error == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(error.0.cast_signed()))
    }
}
