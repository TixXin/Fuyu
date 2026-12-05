use std::{mem::size_of, thread, time::Duration};

use windows::Win32::UI::{
    Input::KeyboardAndMouse::{
        keybd_event, GetAsyncKeyState, GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL, VK_ESCAPE, VK_LBUTTON, VK_LMENU, VK_LSHIFT,
        VK_LWIN, VK_NUMLOCK, VK_RBUTTON, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    },
    WindowsAndMessaging::SetCursorPos,
};

const COPY_BLOCKING_MODIFIERS: [VIRTUAL_KEY; 6] = [VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN];

pub(crate) fn is_shift_key_down() -> bool {
    is_key_down(VK_SHIFT)
}

pub(crate) fn is_left_button_down() -> bool {
    is_key_down(VK_LBUTTON)
}

pub(crate) fn is_any_button_down() -> bool {
    is_key_down(VK_LBUTTON) || is_key_down(VK_RBUTTON)
}

pub(crate) fn send_key_down(key: VIRTUAL_KEY) {
    send_key_event(key, KEYBD_EVENT_FLAGS(0));
}

pub(crate) fn send_key_up(key: VIRTUAL_KEY) {
    send_key_event(key, KEYEVENTF_KEYUP);
}

pub(crate) fn send_copy_shortcut() {
    let key_c = VIRTUAL_KEY(u16::from(b'C'));
    send_key_down(VK_CONTROL);
    send_key_down(key_c);
    send_key_up(key_c);
    send_key_up(VK_CONTROL);
}

pub(crate) fn is_copy_blocking_modifier_down() -> bool {
    COPY_BLOCKING_MODIFIERS.iter().any(|key| is_key_down(*key))
}

pub(crate) fn release_copy_blocking_modifiers() {
    for key in COPY_BLOCKING_MODIFIERS {
        if is_key_down(key) {
            let extended = if key == VK_LSHIFT || key == VK_RSHIFT || key == VK_LMENU { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_EXTENDEDKEY };
            send_key_event(key, KEYEVENTF_KEYUP | extended);
        }
    }
}

pub(crate) fn send_paste_shortcut() {
    let key_v = VIRTUAL_KEY(u16::from(b'V'));
    send_key_down(VK_CONTROL);
    send_key_down(key_v);
    send_key_up(key_v);
    send_key_up(VK_CONTROL);
}

const TYPED_BATCH: usize = 64;

pub(crate) fn send_text(text: &str) {
    let mut inputs = Vec::new();
    for unit in text.replace("\r\n", "\n").encode_utf16() {
        if unit == u16::from(b'\r') {
            continue;
        }
        let (key, scan, flags) = if unit == u16::from(b'\n') { (VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)) } else { (VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE) };
        inputs.push(keyboard_input(key, scan, flags));
        inputs.push(keyboard_input(key, scan, flags | KEYEVENTF_KEYUP));
    }
    for batch in inputs.chunks(TYPED_BATCH) {
        unsafe { SendInput(batch, size_of::<INPUT>() as i32) };
        thread::sleep(Duration::from_millis(4));
    }
}

fn keyboard_input(key: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

pub(crate) fn send_enter() {
    send_key_down(VK_RETURN);
    send_key_up(VK_RETURN);
}

pub(crate) fn is_caps_lock_on() -> bool {
    let state = unsafe { GetKeyState(i32::from(VK_CAPITAL.0)) };
    state & 1 != 0
}

pub(crate) fn is_num_lock_on() -> bool {
    let state = unsafe { GetKeyState(i32::from(VK_NUMLOCK.0)) };
    state & 1 != 0
}

pub(crate) fn turn_off_caps_lock() -> bool {
    if is_caps_lock_on() {
        send_key_down(VK_CAPITAL);
        send_key_up(VK_CAPITAL);
    }
    true
}

pub(crate) fn is_escape_down() -> bool {
    is_key_down(VK_ESCAPE)
}

pub(crate) fn move_cursor(x: i32, y: i32) -> bool {
    unsafe { SetCursorPos(x, y) }.is_ok()
}

pub(crate) fn send_wheel(delta: i32) -> bool {
    send_mouse_wheel(delta, MOUSEEVENTF_WHEEL)
}

pub(crate) fn send_hwheel(delta: i32) -> bool {
    send_mouse_wheel(-delta, MOUSEEVENTF_HWHEEL)
}

fn send_mouse_wheel(delta: i32, flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS) -> bool {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: delta as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) == 1 }
}

fn send_key_event(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) {
    unsafe { keybd_event(key.0 as u8, 0, flags, 0) };
}

fn is_key_down(key: VIRTUAL_KEY) -> bool {
    let state = unsafe { GetAsyncKeyState(i32::from(key.0)) };
    state < 0
}
