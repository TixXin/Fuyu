use std::{
    ffi::{c_int, c_ulong, c_void},
    ptr,
    time::Duration,
};

use app_system_base::{Error, Result};
use fuyu_system_input::keyboard::{Modifier, ParsedKey};
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::NSString;

use crate::{
    paste::{self, Desk as PasteDesk},
    selection::mac,
};

use super::{Desk, Window};

const KEY_RETURN: u16 = 36;
const KEY_TAB: u16 = 48;
const AX_TIMEOUT: f32 = 0.5;
const SESSION_TAP: u32 = 1;
const COMBINED_SESSION_STATE: i32 = 0;
const PERMIT_MOUSE_AND_SYSTEM: u32 = 0x0000_0001 | 0x0000_0004;
const SUPPRESSION_INTERVAL: u32 = 0;
const FLAG_SHIFT: u64 = 0x0002_0000;
const FLAG_CONTROL: u64 = 0x0004_0000;
const FLAG_ALTERNATE: u64 = 0x0008_0000;

const QWERTY_LETTERS: [u16; 26] = [
    0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6,
];
const QWERTY_DIGITS: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
const FUNCTION_CODES: [u16; 20] = [
    122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
];

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateSystemWide() -> *const c_void;
    fn AXUIElementGetPid(element: *const c_void, process: *mut c_int) -> i32;
    fn AXUIElementSetMessagingTimeout(element: *const c_void, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(
        element: *const c_void,
        attribute: *const c_void,
        value: *mut *const c_void,
    ) -> i32;
    fn CGEventSourceCreate(state_id: i32) -> *const c_void;
    fn CGEventSourceSetLocalEventsFilterDuringSuppressionState(
        source: *const c_void,
        filter: u32,
        state: u32,
    );
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *const c_void;
    fn CGEventSetFlags(event: *const c_void, flags: u64);
    fn CGEventKeyboardSetUnicodeString(
        event: *const c_void,
        length: c_ulong,
        chars: *const u16,
    );
    fn CGEventPost(tap: u32, event: *const c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: *const c_void);
    fn CFGetTypeID(value: *const c_void) -> usize;
    fn CFStringGetTypeID() -> usize;
}

struct Held(*const c_void);

impl Drop for Held {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

fn attribute(element: &Held, name: &str) -> Option<Held> {
    let name = NSString::from_str(name);
    let mut value = ptr::null();
    let status = unsafe {
        AXUIElementCopyAttributeValue(element.0, Retained::as_ptr(&name).cast(), &mut value)
    };
    (status == 0 && !value.is_null()).then_some(Held(value))
}

fn text_of(value: &Held) -> Option<String> {
    if unsafe { CFGetTypeID(value.0) != CFStringGetTypeID() } {
        return None;
    }
    let text = unsafe { &*value.0.cast::<NSString>() };
    Some(text.to_string())
}

fn is_ours(element: &Held) -> bool {
    let mut process = 0;
    let status = unsafe { AXUIElementGetPid(element.0, &mut process) };
    status == 0 && u32::try_from(process) == Ok(std::process::id())
}

pub(crate) fn is_password_focused() -> bool {
    autoreleasepool(|_| {
        if !mac::can_read_focus() {
            return false;
        }
        let system = unsafe { AXUIElementCreateSystemWide() };
        if system.is_null() {
            return false;
        }
        let system = Held(system);
        unsafe { AXUIElementSetMessagingTimeout(system.0, AX_TIMEOUT) };
        let Some(front) = attribute(&system, "AXFocusedApplication").filter(|el| !is_ours(el))
        else {
            return false;
        };
        unsafe { AXUIElementSetMessagingTimeout(front.0, AX_TIMEOUT) };
        let Some(focused) = attribute(&front, "AXFocusedUIElement").filter(|el| !is_ours(el))
        else {
            return false;
        };
        unsafe { AXUIElementSetMessagingTimeout(focused.0, AX_TIMEOUT) };
        let role = attribute(&focused, "AXRole").and_then(|value| text_of(&value));
        let subrole = attribute(&focused, "AXSubrole").and_then(|value| text_of(&value));
        role.as_deref() == Some("AXSecureTextField")
            || subrole.as_deref() == Some("AXSecureTextField")
    })
}

fn post_unicode(source: *const c_void, units: &[u16]) -> bool {
    if units.is_empty() {
        return true;
    }
    for down in [true, false] {
        let event = unsafe { CGEventCreateKeyboardEvent(source, 0, down) };
        if event.is_null() {
            return false;
        }
        unsafe {
            CGEventSetFlags(event, 0);
            CGEventKeyboardSetUnicodeString(event, units.len() as c_ulong, units.as_ptr());
            CGEventPost(SESSION_TAP, event);
            CFRelease(event);
        }
    }
    true
}

pub(crate) fn send_piece(piece: &str) -> bool {
    let source = unsafe { CGEventSourceCreate(COMBINED_SESSION_STATE) };
    let source = (!source.is_null()).then_some(Held(source));
    if let Some(source) = &source {
        unsafe {
            CGEventSourceSetLocalEventsFilterDuringSuppressionState(
                source.0,
                PERMIT_MOUSE_AND_SYSTEM,
                SUPPRESSION_INTERVAL,
            );
        }
    }
    let source_ptr = source.as_ref().map_or(ptr::null(), |held| held.0);
    let mut chunk: Vec<u16> = Vec::new();
    for ch in piece.chars() {
        match ch {
            '\n' | '\t' => {
                if !post_unicode(source_ptr, &chunk) {
                    return false;
                }
                chunk.clear();
                mac::tap(if ch == '\n' { KEY_RETURN } else { KEY_TAB }, 0);
            }
            _ => {
                let mut units = [0u16; 2];
                let encoded = ch.encode_utf16(&mut units);
                if chunk.len() + encoded.len() > 20 {
                    if !post_unicode(source_ptr, &chunk) {
                        return false;
                    }
                    chunk.clear();
                }
                chunk.extend_from_slice(encoded);
            }
        }
    }
    post_unicode(source_ptr, &chunk)
}

pub(crate) fn key_code(key: ParsedKey) -> Result<u16> {
    Ok(match key {
        ParsedKey::Letter(byte) => QWERTY_LETTERS[usize::from(byte - b'A')],
        ParsedKey::Digit(byte) => QWERTY_DIGITS[usize::from(byte - b'0')],
        ParsedKey::Function(number @ 1..=20) => FUNCTION_CODES[usize::from(number - 1)],
        ParsedKey::Function(_)
        | ParsedKey::Insert
        | ParsedKey::PrintScreen
        | ParsedKey::Pause => {
            return Err(Error::unsupported("macOS does not have that key"));
        }
        ParsedKey::Enter => KEY_RETURN,
        ParsedKey::Tab => KEY_TAB,
        ParsedKey::Space => 49,
        ParsedKey::Escape => 53,
        ParsedKey::Backspace => 51,
        ParsedKey::Delete => 117,
        ParsedKey::Home => 115,
        ParsedKey::End => 119,
        ParsedKey::PageUp => 116,
        ParsedKey::PageDown => 121,
        ParsedKey::Up => 126,
        ParsedKey::Down => 125,
        ParsedKey::Left => 123,
        ParsedKey::Right => 124,
        ParsedKey::Minus => 0x1B,
        ParsedKey::Equal => 0x18,
        ParsedKey::BracketLeft => 0x21,
        ParsedKey::BracketRight => 0x1E,
        ParsedKey::Backslash => 0x2A,
        ParsedKey::Semicolon => 0x29,
        ParsedKey::Quote => 0x27,
        ParsedKey::Comma => 0x2B,
        ParsedKey::Period => 0x2F,
        ParsedKey::Slash => 0x2C,
        ParsedKey::Backquote => 0x32,
    })
}

pub(crate) fn modifier_flags(modifiers: &[Modifier]) -> u64 {
    let mut flags = 0u64;
    for modifier in modifiers {
        flags |= match modifier {
            Modifier::Ctrl => FLAG_CONTROL,
            Modifier::Alt => FLAG_ALTERNATE,
            Modifier::Shift => FLAG_SHIFT,
            Modifier::Meta => mac::COMMAND,
        };
    }
    flags
}

#[derive(Clone, Copy, Default)]
pub struct System;

impl Desk for System {
    fn unlocked(&self) -> bool {
        paste::System::default().unlocked()
    }

    fn front(&self) -> Option<Window> {
        paste::System::default().front()
    }

    fn is_password(&self, _window: Window) -> bool {
        is_password_focused()
    }

    fn may_send_keys(&self) -> bool {
        paste::System::default().may_send_keys()
    }

    fn pause(&self, duration: Duration) {
        paste::System::default().pause(duration);
    }

    fn type_piece(&self, piece: &str) -> bool {
        send_piece(piece)
    }

    fn tap(&self, key: ParsedKey, modifiers: &[Modifier]) -> Result<()> {
        let code = key_code(key)?;
        mac::tap(code, modifier_flags(modifiers));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use app_system_base::Code;

    use super::*;

    #[test]
    fn mac_key_codes_and_unsupported_keys_match_contract() {
        assert_eq!(key_code(ParsedKey::Letter(b'A')).unwrap(), 0);
        assert_eq!(key_code(ParsedKey::Digit(b'0')).unwrap(), 29);
        assert_eq!(key_code(ParsedKey::Function(20)).unwrap(), 90);
        assert_eq!(key_code(ParsedKey::Escape).unwrap(), 53);
        for missing in [
            ParsedKey::Function(21),
            ParsedKey::Insert,
            ParsedKey::PrintScreen,
            ParsedKey::Pause,
        ] {
            assert_eq!(key_code(missing).unwrap_err().code, Code::Unsupported);
        }
    }
}
