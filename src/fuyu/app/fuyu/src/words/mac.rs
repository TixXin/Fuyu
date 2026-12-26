use std::ffi::c_void;

const UTF8: u32 = 0x0800_0100;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFLocaleCopyPreferredLanguages() -> *const c_void;
    fn CFArrayGetCount(array: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(array: *const c_void, idx: isize) -> *const c_void;
    fn CFStringGetLength(string: *const c_void) -> isize;
    fn CFStringGetMaximumSizeForEncoding(length: isize, encoding: u32) -> isize;
    fn CFStringGetCString(string: *const c_void, buffer: *mut u8, buffer_size: isize, encoding: u32) -> u8;
    fn CFRelease(cf: *const c_void);
}

fn cf_string(raw: *const c_void) -> Option<String> {
    if raw.is_null() {
        return None;
    }
    let length = unsafe { CFStringGetLength(raw) };
    let max = unsafe { CFStringGetMaximumSizeForEncoding(length, UTF8) };
    if max < 0 {
        return None;
    }
    let size = usize::try_from(max).ok()?.checked_add(1)?;
    let mut buffer = vec![0u8; size];
    let ok = unsafe { CFStringGetCString(raw, buffer.as_mut_ptr(), size as isize, UTF8) };
    if ok == 0 {
        return None;
    }
    let end = buffer.iter().position(|byte| *byte == 0).unwrap_or(buffer.len());
    buffer.truncate(end);
    String::from_utf8(buffer).ok()
}

fn preferred_language() -> Option<String> {
    let list = unsafe { CFLocaleCopyPreferredLanguages() };
    if list.is_null() {
        return None;
    }
    let first = if unsafe { CFArrayGetCount(list) } > 0 {
        cf_string(unsafe { CFArrayGetValueAtIndex(list, 0) })
    } else {
        None
    };
    unsafe { CFRelease(list) };
    first
}

fn is_chinese(tag: &str) -> bool {
    let head = tag.trim().split(['-', '_']).next().unwrap_or("");
    head.eq_ignore_ascii_case("zh")
}

pub fn speaks_chinese() -> bool {
    preferred_language().is_some_and(|first| is_chinese(&first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_chinese_language_tags() {
        for tag in ["zh", "zh-Hans", "zh-Hans-CN", "zh-Hant-TW", "zh_CN", "ZH-HK"] {
            assert!(is_chinese(tag), "{tag}");
        }
        for tag in ["", "en", "en-US", "ja-JP", "zhu-CN"] {
            assert!(!is_chinese(tag), "{tag}");
        }
    }

    #[test]
    fn reads_a_preferred_language_from_core_foundation() {
        assert!(preferred_language().is_some_and(|tag| !tag.is_empty()));
    }
}
