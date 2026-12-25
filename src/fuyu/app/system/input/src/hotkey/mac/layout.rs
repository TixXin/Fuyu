use std::ffi::{c_int, c_void};

use global_hotkey::hotkey::{Code, HotKey, Modifiers};

use super::super::{
    Accelerator,
    parse::{ALT, CONTROL, KEY_ESCAPE, KEY_PRINT_SCREEN, KEY_SPACE, SHIFT, WIN},
};

const K_UC_KEY_ACTION_DISPLAY: u16 = 3;
const K_UC_KEY_TRANSLATE_NO_DEAD_KEYS_MASK: u32 = 1;
const PLAIN: u32 = 0;
const COMMAND: u32 = 1;
const SHIFT_MOD: u32 = 2;

const QWERTY_LETTERS: [u16; 26] = [
    0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6,
];
const QWERTY_DIGITS: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];

const FUNCTIONS: [Code; 20] = [
    Code::F1,
    Code::F2,
    Code::F3,
    Code::F4,
    Code::F5,
    Code::F6,
    Code::F7,
    Code::F8,
    Code::F9,
    Code::F10,
    Code::F11,
    Code::F12,
    Code::F13,
    Code::F14,
    Code::F15,
    Code::F16,
    Code::F17,
    Code::F18,
    Code::F19,
    Code::F20,
];

const FIXED_MAC_TO_VIRTUAL: [(u16, u32); 35] = [
    (122, 0x70),
    (120, 0x71),
    (99, 0x72),
    (118, 0x73),
    (96, 0x74),
    (97, 0x75),
    (98, 0x76),
    (100, 0x77),
    (101, 0x78),
    (109, 0x79),
    (103, 0x7A),
    (111, 0x7B),
    (105, 0x7C),
    (107, 0x7D),
    (113, 0x7E),
    (106, 0x7F),
    (64, 0x80),
    (79, 0x81),
    (80, 0x82),
    (90, 0x83),
    (53, KEY_ESCAPE),
    (48, 0x09),
    (36, 0x0D),
    (49, KEY_SPACE),
    (51, 0x08),
    (117, 0x2E),
    (114, 0x2D),
    (115, 0x24),
    (119, 0x23),
    (116, 0x21),
    (121, 0x22),
    (126, 0x26),
    (125, 0x28),
    (123, 0x25),
    (124, 0x27),
];

const PRINTABLE: [(u16, Code); 50] = [
    (0x00, Code::KeyA),
    (0x01, Code::KeyS),
    (0x02, Code::KeyD),
    (0x03, Code::KeyF),
    (0x04, Code::KeyH),
    (0x05, Code::KeyG),
    (0x06, Code::KeyZ),
    (0x07, Code::KeyX),
    (0x08, Code::KeyC),
    (0x09, Code::KeyV),
    (0x0A, Code::IntlBackslash),
    (0x0B, Code::KeyB),
    (0x0C, Code::KeyQ),
    (0x0D, Code::KeyW),
    (0x0E, Code::KeyE),
    (0x0F, Code::KeyR),
    (0x10, Code::KeyY),
    (0x11, Code::KeyT),
    (0x12, Code::Digit1),
    (0x13, Code::Digit2),
    (0x14, Code::Digit3),
    (0x15, Code::Digit4),
    (0x16, Code::Digit6),
    (0x17, Code::Digit5),
    (0x18, Code::Equal),
    (0x19, Code::Digit9),
    (0x1A, Code::Digit7),
    (0x1B, Code::Minus),
    (0x1C, Code::Digit8),
    (0x1D, Code::Digit0),
    (0x1E, Code::BracketRight),
    (0x1F, Code::KeyO),
    (0x20, Code::KeyU),
    (0x21, Code::BracketLeft),
    (0x22, Code::KeyI),
    (0x23, Code::KeyP),
    (0x25, Code::KeyL),
    (0x26, Code::KeyJ),
    (0x27, Code::Quote),
    (0x28, Code::KeyK),
    (0x29, Code::Semicolon),
    (0x2A, Code::Backslash),
    (0x2B, Code::Comma),
    (0x2C, Code::Slash),
    (0x2D, Code::KeyN),
    (0x2E, Code::KeyM),
    (0x2F, Code::Period),
    (0x32, Code::Backquote),
    (0x5D, Code::IntlYen),
    (0x5E, Code::IntlRo),
];

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> *const c_void;
    fn TISGetInputSourceProperty(source: *const c_void, property: *const c_void) -> *const c_void;
    fn LMGetKbdType() -> u8;
    #[allow(clippy::too_many_arguments)]
    fn UCKeyTranslate(
        layout: *const c_void,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        room: usize,
        length: *mut usize,
        text: *mut u16,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
    fn CFDataGetLength(data: *const c_void) -> isize;
    fn CFRelease(value: *const c_void);
}

unsafe extern "C" {
    fn pthread_main_np() -> c_int;
}

#[derive(Default)]
struct Layer {
    letters: [Option<u16>; 26],
    digits: [Option<u16>; 10],
}

impl Layer {
    fn uses(&self, mac_code: u16) -> bool {
        self.letters.contains(&Some(mac_code)) || self.digits.contains(&Some(mac_code))
    }

    unsafe fn fill_from(&mut self, layout: *const c_void, modifiers: u32, keyboard: u32) {
        for &(mac_code, _) in &PRINTABLE {
            let Some(byte) = (unsafe { translate_ascii(layout, mac_code, modifiers, keyboard) })
            else {
                continue;
            };
            if self.uses(mac_code) {
                continue;
            }
            if byte.is_ascii_uppercase() {
                let slot = &mut self.letters[usize::from(byte - b'A')];
                if slot.is_none() {
                    *slot = Some(mac_code);
                }
            } else if byte.is_ascii_digit() {
                let slot = &mut self.digits[usize::from(byte - b'0')];
                if slot.is_none() {
                    *slot = Some(mac_code);
                }
            }
        }
    }

    fn finish(self) -> ([u16; 26], [u16; 10]) {
        let letters =
            std::array::from_fn(|index| self.letters[index].unwrap_or(QWERTY_LETTERS[index]));
        let digits =
            std::array::from_fn(|index| self.digits[index].unwrap_or(QWERTY_DIGITS[index]));
        (letters, digits)
    }
}

unsafe fn translate_ascii(
    layout: *const c_void,
    mac_code: u16,
    modifiers: u32,
    keyboard: u32,
) -> Option<u8> {
    let mut dead = 0u32;
    let mut length = 0usize;
    let mut text = [0u16; 4];
    let status = unsafe {
        UCKeyTranslate(
            layout,
            mac_code,
            K_UC_KEY_ACTION_DISPLAY,
            modifiers,
            keyboard,
            K_UC_KEY_TRANSLATE_NO_DEAD_KEYS_MASK,
            &raw mut dead,
            text.len(),
            &raw mut length,
            text.as_mut_ptr(),
        )
    };
    if status != 0 || length != 1 || text[0] >= 128 {
        return None;
    }
    let byte = (text[0] as u8).to_ascii_uppercase();
    byte.is_ascii_alphanumeric().then_some(byte)
}

unsafe fn uchr_ptr(source: *const c_void) -> Option<*const c_void> {
    if source.is_null() {
        return None;
    }
    let data = unsafe { TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) };
    if data.is_null() || unsafe { CFDataGetLength(data) } <= 0 {
        return None;
    }
    let bytes = unsafe { CFDataGetBytePtr(data) };
    (!bytes.is_null()).then_some(bytes.cast())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    plain_letters: [u16; 26],
    command_letters: [u16; 26],
    plain_digits: [u16; 10],
    command_digits: [u16; 10],
}

impl Layout {
    pub(super) const fn qwerty() -> Self {
        Self {
            plain_letters: QWERTY_LETTERS,
            command_letters: QWERTY_LETTERS,
            plain_digits: QWERTY_DIGITS,
            command_digits: QWERTY_DIGITS,
        }
    }

    pub(super) fn current() -> Self {
        unsafe {
            if pthread_main_np() == 0 {
                return Self::qwerty();
            }
            let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
            let layout = uchr_ptr(source).map_or_else(Self::qwerty, |data| Self::from_uchr(data));
            if !source.is_null() {
                CFRelease(source);
            }
            layout
        }
    }

    pub(super) unsafe fn from_uchr(layout: *const c_void) -> Self {
        let keyboard = u32::from(unsafe { LMGetKbdType() });
        let mut plain = Layer::default();
        for modifiers in [PLAIN, SHIFT_MOD, COMMAND, COMMAND | SHIFT_MOD] {
            unsafe { plain.fill_from(layout, modifiers, keyboard) };
        }
        let mut command = Layer::default();
        for modifiers in [COMMAND, COMMAND | SHIFT_MOD, PLAIN, SHIFT_MOD] {
            unsafe { command.fill_from(layout, modifiers, keyboard) };
        }
        let (plain_letters, plain_digits) = plain.finish();
        let (command_letters, command_digits) = command.finish();
        Self {
            plain_letters,
            command_letters,
            plain_digits,
            command_digits,
        }
    }

    pub(super) fn to_hotkey(self, accelerator: Accelerator) -> Option<HotKey> {
        let mut modifiers = Modifiers::empty();
        for (flag, modifier) in [
            (CONTROL, Modifiers::CONTROL),
            (ALT, Modifiers::ALT),
            (SHIFT, Modifiers::SHIFT),
            (WIN, Modifiers::META),
        ] {
            if accelerator.modifiers & flag != 0 {
                modifiers |= modifier;
            }
        }
        let has_command = accelerator.modifiers & WIN != 0;
        Some(HotKey::new(
            (!modifiers.is_empty()).then_some(modifiers),
            self.key_code(accelerator.key, has_command)?,
        ))
    }

    pub(super) fn virtual_key(&self, mac_code: u16, has_command: bool) -> Option<u32> {
        if let Some((_, virtual_key)) = FIXED_MAC_TO_VIRTUAL
            .iter()
            .find(|(mac, _)| *mac == mac_code)
        {
            return Some(*virtual_key);
        }
        let letters = if has_command {
            &self.command_letters
        } else {
            &self.plain_letters
        };
        if let Some(index) = letters.iter().position(|mac| *mac == mac_code) {
            return Some(u32::from(b'A') + index as u32);
        }
        let digits = if has_command {
            &self.command_digits
        } else {
            &self.plain_digits
        };
        if let Some(index) = digits.iter().position(|mac| *mac == mac_code) {
            return Some(u32::from(b'0') + index as u32);
        }
        None
    }

    fn key_code(&self, code: u32, has_command: bool) -> Option<Code> {
        let offset = |base: u32| usize::try_from(code - base).ok();
        match code {
            0x41..=0x5A => {
                let letters = if has_command {
                    &self.command_letters
                } else {
                    &self.plain_letters
                };
                code_of_mac(letters[offset(0x41)?])
            }
            0x30..=0x39 => {
                let digits = if has_command {
                    &self.command_digits
                } else {
                    &self.plain_digits
                };
                code_of_mac(digits[offset(0x30)?])
            }
            _ => fixed_key_code(code),
        }
    }
}

pub(super) fn is_supported(code: u32) -> bool {
    matches!(code, 0x41..=0x5A | 0x30..=0x39) || fixed_key_code(code).is_some()
}

fn code_of_mac(mac_code: u16) -> Option<Code> {
    PRINTABLE
        .iter()
        .find(|(mac, _)| *mac == mac_code)
        .map(|(_, code)| *code)
}

fn fixed_key_code(code: u32) -> Option<Code> {
    let offset = |base: u32| usize::try_from(code - base).ok();
    Some(match code {
        0x70..=0x83 => FUNCTIONS[offset(0x70)?],
        KEY_ESCAPE => Code::Escape,
        0x09 => Code::Tab,
        0x0D => Code::Enter,
        KEY_SPACE => Code::Space,
        0x08 => Code::Backspace,
        0x2E => Code::Delete,
        0x2D => Code::Insert,
        0x24 => Code::Home,
        0x23 => Code::End,
        0x21 => Code::PageUp,
        0x22 => Code::PageDown,
        0x26 => Code::ArrowUp,
        0x28 => Code::ArrowDown,
        0x25 => Code::ArrowLeft,
        0x27 => Code::ArrowRight,
        KEY_PRINT_SCREEN => Code::PrintScreen,
        _ => return None,
    })
}
