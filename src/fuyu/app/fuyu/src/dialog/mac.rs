use std::{ffi::c_void, ptr};

use crate::words::Lang;

type CFAllocatorRef = *const c_void;
type CFStringRef = *const c_void;
type CFURLRef = *const c_void;
type CFOptionFlags = usize;
type CFTimeInterval = f64;

const UTF8: u32 = 0x0800_0100;
const CAUTION: CFOptionFlags = 2;
const DEFAULT_RESPONSE: CFOptionFlags = 0;
const RESPONSE_MASK: CFOptionFlags = 0x3;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithBytes(
        alloc: CFAllocatorRef,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external_representation: u8,
    ) -> CFStringRef;
    fn CFRelease(cf: *const c_void);
    fn CFUserNotificationDisplayAlert(
        timeout: CFTimeInterval,
        flags: CFOptionFlags,
        icon_url: CFURLRef,
        sound_url: CFURLRef,
        localization_url: CFURLRef,
        alert_header: CFStringRef,
        alert_message: CFStringRef,
        default_button_title: CFStringRef,
        alternate_button_title: CFStringRef,
        other_button_title: CFStringRef,
        response_flags: *mut CFOptionFlags,
    ) -> i32;
}

struct CfStr(CFStringRef);

impl CfStr {
    fn new(text: &str) -> Self {
        let bytes = text.as_bytes();
        let Ok(len) = isize::try_from(bytes.len()) else {
            return Self(ptr::null());
        };
        let raw = unsafe { CFStringCreateWithBytes(ptr::null(), bytes.as_ptr(), len, UTF8, 0) };
        Self(raw)
    }

    fn as_ptr(&self) -> CFStringRef {
        self.0
    }
}

impl Drop for CfStr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn ask_buttons(lang: Lang) -> (&'static str, &'static str) {
    match lang {
        Lang::Zh => ("是", "否"),
        Lang::En => ("Yes", "No"),
    }
}

fn ok_button(lang: Lang) -> &'static str {
    match lang {
        Lang::Zh => "好",
        Lang::En => "OK",
    }
}

fn accepted(status: i32, response: CFOptionFlags) -> bool {
    status == 0 && (response & RESPONSE_MASK) == DEFAULT_RESPONSE
}

fn show(title: &str, text: &str, default_label: &str, alternate_label: Option<&str>) -> bool {
    let header = CfStr::new(title);
    let message = CfStr::new(text);
    let default_button = CfStr::new(default_label);
    let alternate_button = alternate_label.map(CfStr::new);
    let mut response: CFOptionFlags = 0;
    let status = unsafe {
        CFUserNotificationDisplayAlert(
            0.0,
            CAUTION,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            header.as_ptr(),
            message.as_ptr(),
            default_button.as_ptr(),
            alternate_button.as_ref().map_or(ptr::null(), CfStr::as_ptr),
            ptr::null(),
            &mut response,
        )
    };
    accepted(status, response)
}

pub fn ask(title: &str, text: &str, lang: Lang) -> bool {
    let (yes, no) = ask_buttons(lang);
    show(title, text, yes, Some(no))
}

pub fn retry(title: &str, text: &str, lang: Lang) -> bool {
    let (again, leave) = match lang {
        Lang::Zh => ("重试", "退出"),
        Lang::En => ("Try again", "Quit"),
    };
    show(title, text, again, Some(leave))
}

pub fn tell(title: &str, text: &str, lang: Lang) {
    let ok = ok_button(lang);
    let _ = show(title, text, ok, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_labels_cover_chinese_and_english() {
        assert_eq!(ask_buttons(Lang::Zh), ("是", "否"));
        assert_eq!(ask_buttons(Lang::En), ("Yes", "No"));
        assert_eq!(ok_button(Lang::Zh), "好");
        assert_eq!(ok_button(Lang::En), "OK");
    }

    #[test]
    fn only_a_successful_default_button_response_accepts() {
        assert!(accepted(0, DEFAULT_RESPONSE));
        assert!(accepted(0, 0x100 | DEFAULT_RESPONSE));
        assert!(!accepted(0, 1));
        assert!(!accepted(0, 2));
        assert!(!accepted(0, 3));
        assert!(!accepted(-1, DEFAULT_RESPONSE));
    }

    #[test]
    fn cf_strings_handle_unicode_quotes_and_newlines() {
        for text in ["", "Fuyu", "浮屿\n\r\"引号\" \\ 路径"] {
            assert!(!CfStr::new(text).as_ptr().is_null());
        }
    }

    #[test]
    #[ignore = "shows a modal alert on screen; requires a person at the Mac"]
    fn live_dialog_smoke() {
        tell("Fuyu", "Test alert", Lang::En);
    }
}
