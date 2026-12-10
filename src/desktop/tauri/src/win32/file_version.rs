use std::{ffi::c_void, ptr};

use windows::{
    core::{HSTRING, PCWSTR},
    Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
};

fn query<'a>(data: &'a [u8], path: &str, unit: usize) -> Option<&'a [u8]> {
    let path = HSTRING::from(path);
    let mut pointer: *mut c_void = ptr::null_mut();
    let mut length = 0u32;
    let found = unsafe { VerQueryValueW(data.as_ptr().cast(), PCWSTR(path.as_ptr()), &mut pointer, &mut length) };
    if !found.as_bool() || pointer.is_null() || length == 0 {
        return None;
    }
    let start = pointer as usize;
    let base = data.as_ptr() as usize;
    let end = start.checked_add(length as usize * unit)?;
    if start < base || start >= base + data.len() {
        return None;
    }
    let end = end.min(base + data.len());
    Some(&data[start - base..end - base])
}

fn text(bytes: &[u8]) -> Option<String> {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    let value = String::from_utf16_lossy(&units[..end]).trim().to_string();
    (!value.is_empty()).then_some(value)
}

fn translations(data: &[u8]) -> Vec<String> {
    let mut found: Vec<String> = query(data, "\\VarFileInfo\\Translation", 1)
        .map(|bytes| {
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pair| {
                    let language = u16::from_le_bytes([pair[0], pair[1]]);
                    let code_page = u16::from_le_bytes([pair[2], pair[3]]);
                    format!("{language:04x}{code_page:04x}")
                })
                .collect()
        })
        .unwrap_or_default();
    for fallback in ["040904b0", "040904e4", "080404b0"] {
        if !found.iter().any(|item| item == fallback) {
            found.push(fallback.to_string());
        }
    }
    found
}

pub(crate) fn description(file: &str) -> Option<String> {
    let file = HSTRING::from(file);
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(file.as_ptr()), None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(PCWSTR(file.as_ptr()), None, size, data.as_mut_ptr().cast()) }.ok()?;
    translations(&data)
        .into_iter()
        .find_map(|code| query(&data, &format!("\\StringFileInfo\\{code}\\FileDescription"), 2).and_then(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_programs_describe_themselves_and_missing_files_do_not() {
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let notepad = format!("{windows}\\System32\\notepad.exe");
        assert!(description(&notepad).is_some_and(|name| !name.is_empty()));
        assert_eq!(description("C:\\does-not-exist\\nothing.exe"), None);
    }

    #[test]
    fn version_text_stops_at_the_first_nul() {
        let bytes: Vec<u8> = "Steam\0junk".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(text(&bytes).as_deref(), Some("Steam"));
        assert_eq!(text(&[0, 0]), None);
    }
}
