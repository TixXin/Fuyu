use std::{ffi::c_void, fs, io, os::fd::AsRawFd, path::Path};

type CFTypeRef = *const c_void;

const UTF8: u32 = 0x0800_0100;
const FORM_C: isize = 2;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithBytes(
        alloc: CFTypeRef,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external: u8,
    ) -> CFTypeRef;
    fn CFStringCreateMutableCopy(
        alloc: CFTypeRef,
        max_length: isize,
        text: CFTypeRef,
    ) -> *mut c_void;
    fn CFStringNormalize(text: *mut c_void, form: isize);
    fn CFStringGetLength(text: CFTypeRef) -> isize;
    fn CFStringGetMaximumSizeForEncoding(length: isize, encoding: u32) -> isize;
    fn CFStringGetCString(
        text: CFTypeRef,
        buffer: *mut u8,
        buffer_size: isize,
        encoding: u32,
    ) -> u8;
    fn CFRelease(value: CFTypeRef);
}

pub(crate) fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let name = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
    let (from, to) = (name(from)?, name(to)?);
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn same_path(first: &Path, second: &Path) -> bool {
    if first == second {
        return true;
    }
    let left = first.as_os_str().as_encoded_bytes();
    let right = second.as_os_str().as_encoded_bytes();
    if left.is_ascii() && right.is_ascii() {
        return left.eq_ignore_ascii_case(right);
    }
    fold_name(&first.to_string_lossy()) == fold_name(&second.to_string_lossy())
}

pub fn fold_name(text: &str) -> String {
    let lower = text.to_lowercase();
    if lower.is_ascii() || lower.contains('\0') {
        return lower;
    }
    normalize_nfc(&lower).unwrap_or(lower)
}

pub(crate) fn flush_without_full(file: &fs::File, refused: io::Error) -> io::Result<()> {
    match refused.raw_os_error() {
        Some(libc::EINVAL | libc::ENOTTY | libc::ENOTSUP | libc::ENOSYS | libc::EOPNOTSUPP) => {
            if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        }
        _ => Err(refused),
    }
}

fn normalize_nfc(text: &str) -> Option<String> {
    let len = isize::try_from(text.len()).ok()?;
    unsafe {
        let base = CFStringCreateWithBytes(std::ptr::null(), text.as_ptr(), len, UTF8, 0);
        if base.is_null() {
            return None;
        }
        let mutable = CFStringCreateMutableCopy(std::ptr::null(), 0, base);
        CFRelease(base);
        if mutable.is_null() {
            return None;
        }
        CFStringNormalize(mutable, FORM_C);
        let units = CFStringGetLength(mutable);
        let max = CFStringGetMaximumSizeForEncoding(units, UTF8);
        let cap = usize::try_from(max).ok()?.checked_add(1)?;
        let mut buf = vec![0u8; cap];
        let ok = CFStringGetCString(mutable, buf.as_mut_ptr(), cap as isize, UTF8) != 0;
        CFRelease(mutable);
        if !ok {
            return None;
        }
        let end = buf.iter().position(|&byte| byte == 0).unwrap_or(buf.len());
        buf.truncate(end);
        String::from_utf8(buf).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_match_across_case_and_unicode_normalization() {
        assert!(same_path(Path::new("/tmp/two"), Path::new("/tmp/Two")));
        assert!(same_path(
            Path::new("/Volumes/CAFE\u{0301}/note.txt"),
            Path::new("/volumes/Caf\u{00e9}/NOTE.TXT"),
        ));
        assert!(!same_path(
            Path::new("/Volumes/Cafe"),
            Path::new("/Volumes/Caf\u{00e9}"),
        ));
        assert_eq!(fold_name("Cafe\u{0301}"), fold_name("CAF\u{00c9}"));
        assert_eq!(fold_name("浮屿"), "浮屿");
        assert_eq!(fold_name(""), "");
    }
}
