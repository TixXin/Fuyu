use std::{ffi::c_void, path::Path, ptr};

use app_system_base::{Error, Result};
use windows::{
    Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
    core::{HSTRING, PCWSTR},
};

use super::super::win::shortcut_target;

pub(super) fn details(path: &Path) -> Result<(Option<String>, Option<String>)> {
    if !path.is_file() {
        return Err(Error::invalid("expected a program file"));
    }
    let target = if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
    {
        shortcut_target(path)?
    } else {
        None
    };
    let program = target
        .as_deref()
        .map(Path::new)
        .filter(|path| path.is_absolute())
        .unwrap_or(path);
    let Some(data) = version_data(program) else {
        return Ok((None, None));
    };
    let codes = translations(&data);
    let field = |name: &str| {
        codes.iter().find_map(|code| {
            let path = format!(r"\StringFileInfo\{code}\{name}");
            let bytes = query(&data, &path, 2)?;
            let units: Vec<_> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .take_while(|unit| *unit != 0)
                .collect();
            let value = String::from_utf16_lossy(&units).trim().to_owned();
            (!value.is_empty()).then_some(value)
        })
    };
    let name = field("FileDescription").or_else(|| field("ProductName"));
    let version = field("ProductVersion")
        .or_else(|| field("FileVersion"))
        .or_else(|| fixed(&data));
    Ok((name, version))
}

fn version_data(program: &Path) -> Option<Vec<u8>> {
    let file = HSTRING::from(program.as_os_str());
    let name = PCWSTR(file.as_ptr());
    let size = unsafe { GetFileVersionInfoSizeW(name, None) };
    if !(1..=16 * 1024 * 1024).contains(&size) {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(name, None, size, data.as_mut_ptr().cast()) }.ok()?;
    Some(data)
}

fn query<'a>(bytes: &'a [u8], key: &str, width: usize) -> Option<&'a [u8]> {
    let key = HSTRING::from(key);
    let mut found: *mut c_void = ptr::null_mut();
    let mut len = 0;
    let ok = unsafe {
        VerQueryValueW(
            bytes.as_ptr().cast(),
            PCWSTR(key.as_ptr()),
            &mut found,
            &mut len,
        )
    };
    if !ok.as_bool() || len == 0 {
        return None;
    }
    let start = (found as usize).checked_sub(bytes.as_ptr() as usize)?;
    let end = start.checked_add((len as usize).checked_mul(width)?)?;
    bytes.get(start..end)
}

fn translations(bytes: &[u8]) -> Vec<String> {
    let mut codes: Vec<_> = query(bytes, r"\VarFileInfo\Translation", 1)
        .unwrap_or_default()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pair| {
            let lang = u16::from_le_bytes([pair[0], pair[1]]);
            let code = u16::from_le_bytes([pair[2], pair[3]]);
            format!("{lang:04x}{code:04x}")
        })
        .collect();
    codes.extend(["040904b0", "040904e4", "080404b0"].map(str::to_owned));
    codes
}

fn fixed(bytes: &[u8]) -> Option<String> {
    let fixed = query(bytes, r"\", 1)?;
    let word = |i: usize| Some(u32::from_le_bytes(fixed.get(i..i + 4)?.try_into().ok()?));
    if word(0)? != 0xfeef04bd {
        return None;
    }
    let (hi, lo) = (word(8)?, word(12)?);
    Some(format!(
        "{}.{}.{}.{}",
        hi >> 16,
        hi & 65535,
        lo >> 16,
        lo & 65535
    ))
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetPackagesByPackageFamily(
        family: *const u16,
        count: *mut u32,
        names: *mut *mut u16,
        length: *mut u32,
        buffer: *mut u16,
    ) -> i32;
}

pub(super) fn package_version(id: &str) -> Option<String> {
    let family = HSTRING::from(id.split_once('!')?.0);
    let (mut count, mut length) = (0, 0);
    unsafe {
        GetPackagesByPackageFamily(
            family.as_ptr(),
            &mut count,
            ptr::null_mut(),
            &mut length,
            ptr::null_mut(),
        );
    }
    if !(1..=1024).contains(&count) || !(1..=1024 * 1024).contains(&length) {
        return None;
    }
    let mut names = vec![ptr::null_mut(); count as usize];
    let mut data = vec![0; length as usize];
    let result = unsafe {
        GetPackagesByPackageFamily(
            family.as_ptr(),
            &mut count,
            names.as_mut_ptr(),
            &mut length,
            data.as_mut_ptr(),
        )
    };
    if result != 0 {
        return None;
    }
    data.split(|u| *u == 0)
        .filter_map(|name| package_numbers(&String::from_utf16_lossy(name)))
        .max()
        .map(|[a, b, c, d]| format!("{a}.{b}.{c}.{d}"))
}

fn package_numbers(full: &str) -> Option<[u16; 4]> {
    let version = full.split('_').nth(1)?;
    let mut numbers = version.split('.');
    let mut read = || numbers.next()?.parse().ok();
    Some([read()?, read()?, read()?, read()?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_of_packages_are_compared_as_numbers() {
        let newer = package_numbers("Reader_1.10.0.0_x64__abc").unwrap();
        assert!(newer > package_numbers("Reader_1.9.0.0_arm64__abc").unwrap());
        assert_eq!(package_numbers("Reader_1.x.3.4_x64__abc"), None);
    }

    #[test]
    fn a_system_binary_has_a_name_and_version() {
        let root = std::env::var_os("SystemRoot").unwrap();
        let (name, version) = details(&Path::new(&root).join("System32/kernel32.dll")).unwrap();
        assert!(name.is_some());
        assert!(version.is_some());
    }
}
