pub const ALT: u32 = 0x0001;
pub const CONTROL: u32 = 0x0002;
pub const SHIFT: u32 = 0x0004;
pub const WIN: u32 = 0x0008;

pub const KEY_ESCAPE: u32 = 0x1B;
pub const KEY_SPACE: u32 = 0x20;
pub const KEY_V: u32 = 0x56;
pub const KEY_PRINT_SCREEN: u32 = 0x2C;
pub const KEY_PAUSE: u32 = 0x13;

const NAMED: &[(&str, &[&str], u32)] = &[
    ("Esc", &["ESC", "ESCAPE"], KEY_ESCAPE),
    ("Tab", &["TAB"], 0x09),
    ("Enter", &["ENTER", "RETURN"], 0x0D),
    ("Space", &["SPACE"], KEY_SPACE),
    ("Backspace", &["BACKSPACE"], 0x08),
    ("Delete", &["DELETE", "DEL"], 0x2E),
    ("Insert", &["INSERT", "INS"], 0x2D),
    ("Home", &["HOME"], 0x24),
    ("End", &["END"], 0x23),
    ("PageUp", &["PAGEUP", "PAGE UP"], 0x21),
    ("PageDown", &["PAGEDOWN", "PAGE DOWN"], 0x22),
    ("Up", &["UP", "ARROWUP"], 0x26),
    ("Down", &["DOWN", "ARROWDOWN"], 0x28),
    ("Left", &["LEFT", "ARROWLEFT"], 0x25),
    ("Right", &["RIGHT", "ARROWRIGHT"], 0x27),
    (
        "PrintScreen",
        &["PRINTSCREEN", "PRINT SCREEN", "PRTSC", "PRTSCR", "SNAPSHOT"],
        KEY_PRINT_SCREEN,
    ),
    ("Pause", &["PAUSE", "PAUSEBREAK"], KEY_PAUSE),
];

const MODIFIERS: [(u32, &str); 4] = [
    (CONTROL, "Ctrl"),
    (ALT, "Alt"),
    (SHIFT, "Shift"),
    (WIN, "Win"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Accelerator {
    pub modifiers: u32,
    pub key: u32,
}

impl Accelerator {
    pub const ESCAPE: Self = Self {
        modifiers: 0,
        key: KEY_ESCAPE,
    };

    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = 0;
        let mut key = None;
        for part in text
            .split('+')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => modifiers |= CONTROL,
                "alt" | "option" => modifiers |= ALT,
                "shift" => modifiers |= SHIFT,
                "win" | "windows" | "meta" | "cmd" | "command" | "super" => modifiers |= WIN,
                _ => {
                    if key.replace(key_code(part)?).is_some() {
                        return None;
                    }
                }
            }
        }
        let key = key?;
        (modifiers != 0 || stands_alone(key)).then_some(Self { modifiers, key })
    }

    pub fn from_pressed(modifiers: u32, key: u32) -> Option<Self> {
        let known = key_name(key).is_some();
        (known && (modifiers != 0 || stands_alone(key))).then_some(Self { modifiers, key })
    }

    pub fn label(&self) -> String {
        let mut parts: Vec<String> = MODIFIERS
            .iter()
            .filter(|(flag, _)| self.modifiers & flag != 0)
            .map(|(_, name)| (*name).to_string())
            .collect();
        parts.push(key_name(self.key).unwrap_or_else(|| format!("0x{:02X}", self.key)));
        parts.join("+")
    }
}

pub fn stands_alone(key: u32) -> bool {
    matches!(key, 0x70..=0x87 | KEY_PRINT_SCREEN | KEY_PAUSE)
}

fn key_name(key: u32) -> Option<String> {
    match key {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(key).map(|letter| letter.to_string()),
        0x70..=0x87 => Some(format!("F{}", key - 0x70 + 1)),
        _ => NAMED
            .iter()
            .find(|(_, _, code)| *code == key)
            .map(|(name, _, _)| (*name).to_string()),
    }
}

fn key_code(text: &str) -> Option<u32> {
    let upper = text.to_ascii_uppercase();
    if let [byte] = upper.as_bytes()
        && byte.is_ascii_alphanumeric()
    {
        return Some(u32::from(*byte));
    }
    if let Some(number) = upper
        .strip_prefix('F')
        .and_then(|rest| rest.parse::<u32>().ok())
        && (1..=24).contains(&number)
    {
        return Some(0x70 + number - 1);
    }
    NAMED
        .iter()
        .find(|(_, names, _)| names.contains(&upper.as_str()))
        .map(|(_, _, code)| *code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_written_shortcut_reads_back_the_same() {
        for text in [
            "Ctrl+Shift+1",
            "Ctrl+Alt+T",
            "Shift+Win+V",
            "Alt+F5",
            "Alt+Shift+Space",
            "Ctrl+Space",
            "Ctrl+Shift+Left",
        ] {
            let parsed = Accelerator::parse(text).expect(text);
            assert_eq!(parsed.label(), text);
            assert_eq!(
                Accelerator::from_pressed(parsed.modifiers, parsed.key),
                Some(parsed)
            );
        }
    }

    #[test]
    fn only_function_and_utility_keys_work_without_a_modifier() {
        for (text, label) in [
            ("F1", "F1"),
            ("f24", "F24"),
            ("PrtSc", "PrintScreen"),
            ("Pause", "Pause"),
        ] {
            assert_eq!(Accelerator::parse(text).expect(text).label(), label);
        }
        for bare in ["A", "1", "Space", "Esc", "Tab", "Enter", "Left", "Delete"] {
            assert_eq!(Accelerator::parse(bare), None, "{bare}");
        }
        assert_eq!(Accelerator::from_pressed(0, KEY_ESCAPE), None);
    }

    #[test]
    fn nonsense_is_refused() {
        for text in [
            "",
            "Ctrl",
            "Ctrl+Alt",
            "Ctrl+A+B",
            "Ctrl+F25",
            "Ctrl+Hyper+A",
            "Ctrl+ ",
        ] {
            assert_eq!(Accelerator::parse(text), None, "{text}");
        }
        assert_eq!(Accelerator::from_pressed(CONTROL, 0xBA), None);
    }
}
