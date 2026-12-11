use std::{ffi::c_char, thread, time::Duration};

use crate::computer_control::keys::{Key, Modifiers};

use objc2_core_foundation::{CFDictionary, CGPoint};
use objc2_core_graphics::{
    CGError, CGEvent, CGEventFilterMask, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventSuppressionState,
    CGEventTapLocation, CGKeyCode, CGMouseButton, CGPreflightPostEventAccess, CGRequestPostEventAccess, CGScrollEventUnit,
    CGWarpMouseCursorPosition,
};

pub(crate) fn is_left_button_down() -> bool {
    CGEventSource::button_state(CGEventSourceStateID::CombinedSessionState, CGMouseButton::Left)
}

pub(crate) fn cursor_point() -> (f64, f64) {
    CGEvent::new(None)
        .map(|event| {
            let point = CGEvent::location(Some(&event));
            (point.x, point.y)
        })
        .unwrap_or((0.0, 0.0))
}

const KEY_C: CGKeyCode = 8;
const KEY_V: CGKeyCode = 9;
const KEY_RETURN: CGKeyCode = 36;
const KEY_ESCAPE: CGKeyCode = 53;
const WHEEL_NOTCH: i32 = 120;
const LINES_PER_NOTCH: i32 = 3;

pub(crate) fn is_escape_down() -> bool {
    CGEventSource::key_state(CGEventSourceStateID::CombinedSessionState, KEY_ESCAPE)
}

pub(crate) fn is_v_key_down() -> bool {
    CGEventSource::key_state(CGEventSourceStateID::CombinedSessionState, KEY_V)
}

pub(crate) fn is_shift_key_down() -> bool {
    CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState).contains(CGEventFlags::MaskShift)
}

const HID_SYSTEM: &[u8] = b"IOHIDSystem\0";
const HID_PARAM_CONNECT: u32 = 1;
const HID_CAPS_LOCK_STATE: i32 = 1;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut CFDictionary;
    fn IOServiceGetMatchingService(main_port: u32, matching: *mut CFDictionary) -> u32;
    fn IOServiceOpen(service: u32, owning_task: u32, kind: u32, connect: *mut u32) -> i32;
    fn IOServiceClose(connect: u32) -> i32;
    fn IOObjectRelease(object: u32) -> i32;
    fn IOHIDSetModifierLockState(connect: u32, selector: i32, state: bool) -> i32;
}

extern "C" {
    static mach_task_self_: u32;
}

pub(crate) fn is_caps_lock_on() -> bool {
    CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState).contains(CGEventFlags::MaskAlphaShift)
}

pub(crate) fn is_num_lock_on() -> bool {
    false
}

pub(crate) fn turn_off_caps_lock() -> bool {
    let matching = unsafe { IOServiceMatching(HID_SYSTEM.as_ptr().cast()) };
    if matching.is_null() {
        return false;
    }
    let service = unsafe { IOServiceGetMatchingService(0, matching) };
    if service == 0 {
        return false;
    }
    let mut connect = 0;
    let opened = unsafe { IOServiceOpen(service, mach_task_self_, HID_PARAM_CONNECT, &mut connect) };
    unsafe { IOObjectRelease(service) };
    if opened != 0 {
        return false;
    }
    let result = unsafe { IOHIDSetModifierLockState(connect, HID_CAPS_LOCK_STATE, false) };
    unsafe { IOServiceClose(connect) };
    result == 0
}

pub(crate) fn is_command_key_down() -> bool {
    CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState).contains(CGEventFlags::MaskCommand)
}

pub(crate) fn move_cursor(x: i32, y: i32) -> bool {
    CGWarpMouseCursorPosition(CGPoint::new(f64::from(x), f64::from(y))) == CGError::Success
}

pub(crate) fn send_wheel(delta: i32) -> bool {
    let lines = delta * LINES_PER_NOTCH / WHEEL_NOTCH;
    let Some(event) = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Line, 1, lines, 0, 0) else {
        return false;
    };
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    true
}

pub(crate) fn send_hwheel(delta: i32) -> bool {
    let lines = delta * LINES_PER_NOTCH / WHEEL_NOTCH;
    let Some(event) = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Line, 2, 0, lines, 0) else {
        return false;
    };
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    true
}

pub(crate) fn can_post_keys() -> bool {
    CGPreflightPostEventAccess()
}

pub(crate) fn ask_to_post_keys() -> bool {
    CGRequestPostEventAccess()
}

const LEFT_COMMAND_DEVICE_MASK: u64 = 0x0000_0008;
const KEY_TAP_HOLD: Duration = Duration::from_millis(12);

fn command_flags() -> CGEventFlags {
    CGEventFlags::from_bits_retain(CGEventFlags::MaskCommand.0 | LEFT_COMMAND_DEVICE_MASK)
}

fn tap_key(key: CGKeyCode, flags: CGEventFlags) {
    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState);
    if let Some(source) = source.as_deref() {
        CGEventSource::set_local_events_filter_during_suppression_state(
            Some(source),
            CGEventFilterMask::PermitLocalMouseEvents | CGEventFilterMask::PermitSystemDefinedEvents,
            CGEventSuppressionState::EventSuppressionStateSuppressionInterval,
        );
    }
    for (index, down) in [true, false].into_iter().enumerate() {
        if index > 0 {
            thread::sleep(KEY_TAP_HOLD);
        }
        let Some(event) = CGEvent::new_keyboard_event(source.as_deref(), key, down) else {
            return;
        };
        CGEvent::set_flags(Some(&event), flags);
        CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
    }
}

pub(crate) fn send_copy_shortcut() {
    tap_key(KEY_C, command_flags());
}

pub(crate) fn send_paste_shortcut() {
    tap_key(KEY_V, command_flags());
}

const TYPED_CHUNK_UNITS: usize = 20;

pub(crate) fn send_text(text: &str) {
    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState);
    for (index, line) in text.replace("\r\n", "\n").split('\n').enumerate() {
        if index > 0 {
            tap_key(KEY_RETURN, CGEventFlags::empty());
        }
        let mut chunk: Vec<u16> = Vec::new();
        for character in line.chars().filter(|character| *character != '\r') {
            let mut buffer = [0u16; 2];
            let units = character.encode_utf16(&mut buffer);
            if chunk.len() + units.len() > TYPED_CHUNK_UNITS {
                post_unicode(source.as_deref(), &chunk);
                chunk.clear();
            }
            chunk.extend_from_slice(units);
        }
        if !chunk.is_empty() {
            post_unicode(source.as_deref(), &chunk);
        }
    }
}

fn post_unicode(source: Option<&CGEventSource>, units: &[u16]) {
    for down in [true, false] {
        let Some(event) = CGEvent::new_keyboard_event(source, 0, down) else {
            return;
        };
        CGEvent::set_flags(Some(&event), CGEventFlags::empty());
        unsafe { CGEvent::keyboard_set_unicode_string(Some(&event), units.len() as _, units.as_ptr()) };
        CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
    }
    thread::sleep(Duration::from_millis(4));
}

pub(crate) fn send_enter() {
    tap_key(KEY_RETURN, CGEventFlags::empty());
}

const LETTER_CODES: [CGKeyCode; 26] = [0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6];
const DIGIT_CODES: [CGKeyCode; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
const FUNCTION_CODES: [CGKeyCode; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];

fn key_code(key: Key) -> CGKeyCode {
    match key {
        Key::Letter(byte) => LETTER_CODES[usize::from(byte.saturating_sub(b'a')).min(25)],
        Key::Digit(byte) => DIGIT_CODES[usize::from(byte.saturating_sub(b'0')).min(9)],
        Key::Enter => KEY_RETURN,
        Key::Tab => 48,
        Key::Space => 49,
        Key::Escape => 53,
        Key::Backspace => 51,
        Key::Delete => 117,
        Key::Up => 126,
        Key::Down => 125,
        Key::Left => 123,
        Key::Right => 124,
        Key::Home => 115,
        Key::End => 119,
        Key::PageUp => 116,
        Key::PageDown => 121,
        Key::Function(number) => FUNCTION_CODES[usize::from(number.saturating_sub(1)).min(11)],
    }
}

fn modifier_flags(modifiers: Modifiers) -> CGEventFlags {
    let mut bits = 0;
    if modifiers.ctrl {
        bits |= CGEventFlags::MaskControl.0;
    }
    if modifiers.shift {
        bits |= CGEventFlags::MaskShift.0;
    }
    if modifiers.alt {
        bits |= CGEventFlags::MaskAlternate.0;
    }
    if modifiers.meta {
        bits |= CGEventFlags::MaskCommand.0;
    }
    CGEventFlags::from_bits_retain(bits)
}

pub(crate) fn send_key(key: Key, modifiers: Modifiers) -> bool {
    if !can_post_keys() {
        return false;
    }
    tap_key(key_code(key), modifier_flags(modifiers));
    true
}

pub(crate) fn type_text(text: &str) -> bool {
    if !can_post_keys() {
        return false;
    }
    send_text(text);
    true
}

#[cfg(test)]
mod tests {
    use super::{cursor_point, is_left_button_down};

    #[test]
    fn mouse_queries_work_off_main_thread() {
        let handle = std::thread::spawn(|| {
            let _ = is_left_button_down();
            let (x, y) = cursor_point();
            x.is_finite() && y.is_finite()
        });
        assert_eq!(handle.join().ok(), Some(true));
    }
}

