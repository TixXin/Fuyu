use std::{mem::size_of, thread, time::Duration};

use app_system_base::{Error, Result};
use fuyu_system_input::keyboard::{Modifier, ParsedKey};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    },
    UI::{
        Accessibility::{CUIAutomation8, IUIAutomation2},
        Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
            KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_BACK, VK_CONTROL,
            VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT,
            VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4,
            VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS,
            VK_PAUSE, VK_PRIOR, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN,
            VK_SHIFT, VK_SNAPSHOT, VK_SPACE, VK_TAB, VK_UP, keybd_event,
        },
        WindowsAndMessaging::GetClassNameW,
    },
};

use crate::selection::{Program, win};

use super::{Desk, Window};

const REMOTE_PROGRAMS: [&str; 6] = [
    "mstsc.exe",
    "msrdc.exe",
    "windows365.exe",
    "vmconnect.exe",
    "vmware.exe",
    "vmware-vmx.exe",
];
const CLASS_UNITS: usize = 256;
const UIA_TIMEOUT_MS: u32 = 1_000;
const RELEASE_LIMIT: Duration = Duration::from_millis(1_000);
const RELEASE_POLL: Duration = Duration::from_millis(10);
const HELD_MODIFIERS: [(VIRTUAL_KEY, bool); 8] = [
    (VK_LCONTROL, false),
    (VK_RCONTROL, true),
    (VK_LMENU, false),
    (VK_RMENU, true),
    (VK_LSHIFT, false),
    (VK_RSHIFT, false),
    (VK_LWIN, true),
    (VK_RWIN, true),
];

#[derive(Clone, Copy, Default)]
pub struct System;

impl Desk for System {
    fn unlocked(&self) -> bool {
        matches!(app_system_machine::power::is_locked(), Ok(false))
    }

    fn front(&self) -> Option<Window> {
        let front = win::front();
        if front.window == 0 || front.process == 0 {
            return None;
        }
        let path = win::image_path(front.process).unwrap_or_default();
        let class = window_class(HWND(front.window as *mut _));
        Some(describe_window(front.window, front.process, &path, &class))
    }

    fn is_password(&self, _window: Window) -> bool {
        is_password_focused()
    }

    fn let_go(&self) {
        release_all_modifiers(thread::sleep);
    }

    fn type_piece(&self, piece: &str) -> bool {
        send_piece(piece)
    }

    fn tap(&self, key: ParsedKey, modifiers: &[Modifier]) -> Result<()> {
        send_key(key, modifiers)
    }
}

pub(crate) fn describe_window(id: isize, process: u32, path: &str, class: &str) -> Window {
    let name = path.rsplit(['\\', '/']).next().unwrap_or_default();
    let program = Program {
        path: path.to_owned(),
        class: class.to_owned(),
    };
    Window {
        id,
        own: process == std::process::id(),
        elevated: win::is_elevated(process) == Some(true)
            && win::is_elevated(std::process::id()) == Some(false),
        remote: REMOTE_PROGRAMS
            .iter()
            .any(|remote| remote.eq_ignore_ascii_case(name)),
        secret: program.keeps_secrets(),
    }
}

pub(crate) fn window_class(window: HWND) -> String {
    let mut class = [0u16; CLASS_UNITS];
    let length = unsafe { GetClassNameW(window, &mut class) };
    String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0)])
}

pub(crate) fn is_password_focused() -> bool {
    let ready = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let password = read_password_focus().unwrap_or(false);
    if ready.is_ok() {
        unsafe { CoUninitialize() };
    }
    password
}

fn read_password_focus() -> windows::core::Result<bool> {
    unsafe {
        let automation: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        automation.SetConnectionTimeout(UIA_TIMEOUT_MS)?;
        automation.SetTransactionTimeout(UIA_TIMEOUT_MS)?;
        let focused = automation.GetFocusedElement()?;
        Ok(focused.CurrentIsPassword()?.as_bool())
    }
}

pub(crate) fn release_all_modifiers(mut pause: impl FnMut(Duration)) {
    let mut waited = Duration::ZERO;
    while HELD_MODIFIERS.iter().any(|(key, _)| win::key_state(key.0 as u8).0) {
        if waited >= RELEASE_LIMIT {
            for (key, extended) in HELD_MODIFIERS {
                if win::key_state(key.0 as u8).0 {
                    let flags = if extended {
                        KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY
                    } else {
                        KEYEVENTF_KEYUP
                    };
                    unsafe { keybd_event(key.0 as u8, 0, flags, 0) };
                }
            }
            return;
        }
        pause(RELEASE_POLL);
        waited += RELEASE_POLL;
    }
}

fn keyboard_input(key: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

pub(crate) fn send_piece(piece: &str) -> bool {
    let mut inputs = Vec::new();
    for ch in piece.chars() {
        match ch {
            '\n' => {
                inputs.push(keyboard_input(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)));
                inputs.push(keyboard_input(VK_RETURN, 0, KEYEVENTF_KEYUP));
            }
            '\t' => {
                inputs.push(keyboard_input(VK_TAB, 0, KEYBD_EVENT_FLAGS(0)));
                inputs.push(keyboard_input(VK_TAB, 0, KEYEVENTF_KEYUP));
            }
            _ => {
                let mut units = [0u16; 2];
                for unit in ch.encode_utf16(&mut units).iter().copied() {
                    inputs.push(keyboard_input(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE));
                    inputs.push(keyboard_input(
                        VIRTUAL_KEY(0),
                        unit,
                        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    ));
                }
            }
        }
    }
    if inputs.is_empty() {
        return true;
    }
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

pub(crate) fn virtual_key(key: ParsedKey) -> (VIRTUAL_KEY, bool) {
    match key {
        ParsedKey::Letter(byte) => (VIRTUAL_KEY(u16::from(byte)), false),
        ParsedKey::Digit(byte) => (VIRTUAL_KEY(u16::from(byte)), false),
        ParsedKey::Function(number) => (
            VIRTUAL_KEY(VK_F1.0 + u16::from(number.saturating_sub(1))),
            false,
        ),
        ParsedKey::Enter => (VK_RETURN, false),
        ParsedKey::Tab => (VK_TAB, false),
        ParsedKey::Space => (VK_SPACE, false),
        ParsedKey::Escape => (VK_ESCAPE, false),
        ParsedKey::Backspace => (VK_BACK, false),
        ParsedKey::Delete => (VK_DELETE, true),
        ParsedKey::Insert => (VK_INSERT, true),
        ParsedKey::Home => (VK_HOME, true),
        ParsedKey::End => (VK_END, true),
        ParsedKey::PageUp => (VK_PRIOR, true),
        ParsedKey::PageDown => (VK_NEXT, true),
        ParsedKey::Up => (VK_UP, true),
        ParsedKey::Down => (VK_DOWN, true),
        ParsedKey::Left => (VK_LEFT, true),
        ParsedKey::Right => (VK_RIGHT, true),
        ParsedKey::PrintScreen => (VK_SNAPSHOT, true),
        ParsedKey::Pause => (VK_PAUSE, false),
        ParsedKey::Minus => (VK_OEM_MINUS, false),
        ParsedKey::Equal => (VK_OEM_PLUS, false),
        ParsedKey::BracketLeft => (VK_OEM_4, false),
        ParsedKey::BracketRight => (VK_OEM_6, false),
        ParsedKey::Backslash => (VK_OEM_5, false),
        ParsedKey::Semicolon => (VK_OEM_1, false),
        ParsedKey::Quote => (VK_OEM_7, false),
        ParsedKey::Comma => (VK_OEM_COMMA, false),
        ParsedKey::Period => (VK_OEM_PERIOD, false),
        ParsedKey::Slash => (VK_OEM_2, false),
        ParsedKey::Backquote => (VK_OEM_3, false),
    }
}

fn modifier_key(modifier: Modifier) -> (VIRTUAL_KEY, KEYBD_EVENT_FLAGS) {
    match modifier {
        Modifier::Ctrl => (VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
        Modifier::Alt => (VK_MENU, KEYBD_EVENT_FLAGS(0)),
        Modifier::Shift => (VK_SHIFT, KEYBD_EVENT_FLAGS(0)),
        Modifier::Meta => (VK_LWIN, KEYEVENTF_EXTENDEDKEY),
    }
}

pub(crate) fn send_key(key: ParsedKey, modifiers: &[Modifier]) -> Result<()> {
    let held: Vec<(VIRTUAL_KEY, KEYBD_EVENT_FLAGS)> =
        modifiers.iter().copied().map(modifier_key).collect();
    let (target, extended) = virtual_key(key);
    let flags = if extended {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    let mut inputs: Vec<INPUT> = held
        .iter()
        .map(|(vk, mod_flags)| keyboard_input(*vk, 0, *mod_flags))
        .collect();
    inputs.push(keyboard_input(target, 0, flags));
    inputs.push(keyboard_input(target, 0, flags | KEYEVENTF_KEYUP));
    inputs.extend(
        held.iter()
            .rev()
            .map(|(vk, mod_flags)| keyboard_input(*vk, 0, *mod_flags | KEYEVENTF_KEYUP)),
    );
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(Error::failed("Windows rejected the key press"))
    }
}
