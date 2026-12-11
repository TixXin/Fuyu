#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Key {
    Letter(u8),
    Digit(u8),
    Enter,
    Tab,
    Space,
    Escape,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Function(u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Modifiers {
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
    pub(crate) alt: bool,
    pub(crate) meta: bool,
}

pub(crate) const MAX_TYPED_CHARS: usize = 2000;

pub(crate) fn parse_key(name: &str) -> Option<Key> {
    let lower = name.trim().to_ascii_lowercase();
    if lower.len() == 1 {
        let byte = lower.as_bytes()[0];
        return match byte {
            b'a'..=b'z' => Some(Key::Letter(byte)),
            b'0'..=b'9' => Some(Key::Digit(byte)),
            _ => None,
        };
    }
    if let Some(number) = lower.strip_prefix('f').and_then(|rest| rest.parse::<u8>().ok()) {
        return (1..=12).contains(&number).then_some(Key::Function(number));
    }
    Some(match lower.as_str() {
        "enter" | "return" => Key::Enter,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "escape" | "esc" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "up" | "arrowup" => Key::Up,
        "down" | "arrowdown" => Key::Down,
        "left" | "arrowleft" => Key::Left,
        "right" | "arrowright" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        _ => return None,
    })
}

pub(crate) fn parse_modifiers(names: &[String]) -> Option<Modifiers> {
    let mut modifiers = Modifiers::default();
    for name in names {
        match name.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => modifiers.ctrl = true,
            "shift" => modifiers.shift = true,
            "alt" | "option" => modifiers.alt = true,
            "meta" | "cmd" | "command" | "win" => modifiers.meta = true,
            _ => return None,
        }
    }
    Some(modifiers)
}

pub(crate) fn typed_text(text: &str) -> Option<&str> {
    let count = text.chars().count();
    let clean = !text.chars().any(|character| character.is_control() && character != '\n' && character != '\t');
    (count > 0 && count <= MAX_TYPED_CHARS && clean).then_some(text)
}
