use std::ffi::c_void;

use core_foundation::{
    base::{CFAllocatorRef, CFRelease, CFTypeRef, TCFType},
    string::{CFString, CFStringRef},
};

const NO_STYLE: isize = 0;
const SHORT_STYLE: isize = 1;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFLocaleCopyCurrent() -> *const c_void;
    fn CFDateFormatterCreate(allocator: CFAllocatorRef, locale: *const c_void, date: isize, time: isize) -> *const c_void;
    fn CFDateFormatterGetFormat(formatter: *const c_void) -> CFStringRef;
}

pub(super) fn zone_name() -> Option<String> {
    let link = std::fs::read_link("/etc/localtime").ok()?;
    link.to_str()?.split_once("zoneinfo/").map(|(_, name)| name.to_owned())
}

pub(super) fn time_pattern() -> Option<String> {
    unsafe {
        let locale = CFLocaleCopyCurrent();
        if locale.is_null() {
            return None;
        }
        let formatter = CFDateFormatterCreate(std::ptr::null(), locale, NO_STYLE, SHORT_STYLE);
        CFRelease(locale as CFTypeRef);
        if formatter.is_null() {
            return None;
        }
        let format = CFDateFormatterGetFormat(formatter);
        let pattern = (!format.is_null()).then(|| CFString::wrap_under_get_rule(format).to_string());
        CFRelease(formatter as CFTypeRef);
        pattern
    }
}
