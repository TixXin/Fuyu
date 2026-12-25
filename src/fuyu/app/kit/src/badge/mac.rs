use std::ffi::{c_int, c_void};

const DIGIT_KEYS: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
const LETTER_KEY: u16 = 0;
const SPACE_KEY: u16 = 49;
const PLAIN: u32 = 0;
const COMMAND: u32 = 1;
const SHIFT: u32 = 2;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *const c_void;
    fn TISGetInputSourceProperty(source: *const c_void, property: *const c_void) -> *const c_void;
    fn LMGetKbdType() -> u8;
    #[allow(clippy::too_many_arguments)]
    fn UCKeyTranslate(layout: *const c_void, key: u16, action: u16, modifiers: u32, keyboard: u32, options: u32, dead: *mut u32, room: usize, length: *mut usize, text: *mut u16) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
    fn CFRelease(one: *const c_void);
}

unsafe extern "C" {
    fn pthread_main_np() -> c_int;
}

unsafe fn typed(layout: *const c_void, key: u16, modifiers: u32) -> String {
    let (mut dead, mut length, mut text) = (0, 0, [0u16; 4]);
    unsafe {
        let keyboard = u32::from(LMGetKbdType());
        UCKeyTranslate(layout, key, 0, modifiers, keyboard, 0, &raw mut dead, text.len(), &raw mut length, text.as_mut_ptr());
        if dead != 0 {
            UCKeyTranslate(layout, SPACE_KEY, 0, modifiers, keyboard, 0, &raw mut dead, text.len(), &raw mut length, text.as_mut_ptr());
        }
    }
    String::from_utf16_lossy(&text[..length.min(text.len())])
}

pub(crate) unsafe fn above_digits(layout: *const c_void, command: bool) -> [String; 10] {
    let typed = |key, modifiers| unsafe { typed(layout, key, modifiers) };
    let command = command || !typed(LETTER_KEY, PLAIN).is_ascii() && typed(LETTER_KEY, COMMAND).is_ascii();
    DIGIT_KEYS.map(|key| {
        let (alone, both) = (typed(key, COMMAND), typed(key, COMMAND | SHIFT));
        if command && both != alone { both } else { typed(key, SHIFT) }
    })
}

pub(crate) fn now_above_digits(command: bool) -> Option<[String; 10]> {
    unsafe {
        if pthread_main_np() == 0 {
            return None;
        }
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return None;
        }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        let found = (!data.is_null()).then(|| above_digits(CFDataGetBytePtr(data).cast(), command));
        CFRelease(source);
        found
    }
}
