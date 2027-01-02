use super::{keys::Held, layout::Step};

pub const DIGIT_MODIFIERS: &str = "Alt";
pub const NEXT: &str = "Ctrl+Tab";
pub const PREVIOUS: &str = "Ctrl+Shift+Tab";
const RESERVED: [&str; 4] = ["Alt+Tab", "Alt+Shift+Tab", "Win+Tab", "Shift+Win+Tab"];

fn modifier(part: &str) -> Option<fn(&mut Held)> {
    Some(match part.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => |held| held.ctrl = true,
        "alt" | "option" => |held| held.alt = true,
        "shift" => |held| held.shift = true,
        "win" | "windows" | "meta" | "cmd" | "command" | "super" => |held| held.win = true,
        _ => return None,
    })
}

fn joined(held: Held, key: Option<&str>) -> String {
    [
        (held.ctrl, "Ctrl"),
        (held.alt, "Alt"),
        (held.shift, "Shift"),
        (held.win, "Win"),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .chain(key)
    .collect::<Vec<_>>()
    .join("+")
}

fn is_standalone(label: &str) -> bool {
    let function = label
        .strip_prefix('F')
        .and_then(|number| number.parse::<u8>().ok())
        .is_some_and(|number| (1..=24).contains(&number));
    function || matches!(label, "PrintScreen" | "Pause")
}

fn key_label(key: &str) -> Option<String> {
    if key == " " {
        return Some("Space".to_owned());
    }
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    let named = match upper.as_str() {
        "SPACE" | "SPACEBAR" => "Space",
        "ESCAPE" | "ESC" => "Esc",
        "ARROWUP" | "UP" => "Up",
        "ARROWDOWN" | "DOWN" => "Down",
        "ARROWLEFT" | "LEFT" => "Left",
        "ARROWRIGHT" | "RIGHT" => "Right",
        "PRINTSCREEN" | "PRINT SCREEN" | "PRTSC" | "PRTSCR" | "SNAPSHOT" => "PrintScreen",
        "PAUSE" | "PAUSEBREAK" => "Pause",
        "TAB" => "Tab",
        "ENTER" | "RETURN" => "Enter",
        "BACKSPACE" => "Backspace",
        "DELETE" | "DEL" => "Delete",
        "INSERT" | "INS" => "Insert",
        "HOME" => "Home",
        "END" => "End",
        "PAGEUP" | "PAGE UP" => "PageUp",
        "PAGEDOWN" | "PAGE DOWN" => "PageDown",
        _ if is_standalone(&upper) || upper.chars().count() == 1 => return Some(upper),
        _ => return Some(trimmed.to_owned()),
    };
    Some(named.to_owned())
}

pub fn digit_modifiers(value: &str) -> String {
    let mut held = Held::default();
    for part in value
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        match modifier(part) {
            Some(press) => press(&mut held),
            None => return DIGIT_MODIFIERS.to_owned(),
        }
    }
    if held.win || held == Held::default() {
        return DIGIT_MODIFIERS.to_owned();
    }
    joined(held, None)
}

pub fn normalize(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (head, mut key) = match trimmed
        .strip_suffix('+')
        .and_then(|rest| rest.trim_end().strip_suffix('+'))
    {
        Some(prefix) => (prefix, Some("+".to_owned())),
        None => (trimmed, None),
    };
    if head.trim().is_empty() {
        return None;
    }
    let mut held = Held::default();
    for raw in head.split('+') {
        let part = raw.trim();
        if part.is_empty() {
            return None;
        }
        match modifier(part) {
            Some(press) => press(&mut held),
            None => {
                if key.is_some() {
                    return None;
                }
                key = key_label(part);
            }
        }
    }
    let key = key?;
    if held == Held::default() && !is_standalone(&key) {
        return None;
    }
    let shortcut = joined(held, Some(&key));
    (!RESERVED.contains(&shortcut.as_str())).then_some(shortcut)
}

pub fn in_effect(saved: &str, usual: &str) -> String {
    normalize(saved).unwrap_or_else(|| usual.to_owned())
}

pub fn pressed_digit(key: &str, held: Held, repeat: bool, modifiers: &str) -> Option<usize> {
    let digit = key.parse::<usize>().ok().filter(|_| key.len() == 1)?;
    let matches = !repeat && !held.win && joined(held, None) == digit_modifiers(modifiers);
    (matches && digit > 0).then_some(digit)
}

pub fn pressed_cycle(
    key: &str,
    held: Held,
    repeat: bool,
    next: &str,
    previous: &str,
) -> Option<Step> {
    if repeat {
        return None;
    }
    let label = key_label(key)?;
    let pressed = joined(held, Some(&label));
    if pressed == in_effect(previous, PREVIOUS) {
        Some(Step::Back)
    } else if pressed == in_effect(next, NEXT) {
        Some(Step::Forward)
    } else {
        None
    }
}
