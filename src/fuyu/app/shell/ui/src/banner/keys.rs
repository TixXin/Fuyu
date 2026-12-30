use std::collections::HashMap;

use app_kit::{badge::Keys, button::Button};
use gpui::{Keystroke, Modifiers, SharedString};

use super::Reason;
use crate::CardKeyStatus;

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) enum AnswerKey {
    #[default]
    None,
    Window(SharedString),
    Hint(SharedString),
    Conflict,
    Unavailable,
}

impl AnswerKey {
    pub fn hint(key: &str) -> Self {
        Self::Hint(Keys::system_wide(key).shown())
    }

    pub fn system(key: &str, status: Option<CardKeyStatus>) -> Self {
        match status {
            Some(CardKeyStatus::Registered) => Self::hint(key),
            Some(CardKeyStatus::Conflict) => Self::Conflict,
            Some(CardKeyStatus::Invalid | CardKeyStatus::Unavailable) => Self::Unavailable,
            Some(CardKeyStatus::Pending) | None => Self::None,
        }
    }

    pub(super) fn apply(&self, button: Button) -> Button {
        match self {
            Self::Window(key) => button.shortcut(key.clone()),
            Self::Hint(key) => button.shortcut_hint(key.clone()),
            _ => button,
        }
    }

    pub(super) fn reason(&self) -> Option<Reason> {
        match self {
            Self::Conflict => Some(Reason::Conflict),
            Self::Unavailable => Some(Reason::Unavailable),
            _ => None,
        }
    }
}

fn local_key(text: &str) -> Option<(Keystroke, SharedString)> {
    let keys = Keys::system_wide(text);
    let mut stroke = keys.keystroke()?;
    let key = stroke.key.as_str();
    if let Some(number) = key.strip_prefix('f').and_then(|digits| digits.parse::<u32>().ok()) {
        if !(1..=24).contains(&number) {
            return None;
        }
        let binding = match keys.accelerator()?.rsplit_once('+') {
            Some((mods, _)) => format!("{mods}+F{number}"),
            None => format!("F{number}"),
        };
        stroke.key = format!("f{number}");
        return Some((stroke, Keys::system_wide(&binding).shown()));
    }
    if stroke.modifiers == Modifiers::default() && !matches!(key, "printscreen" | "pause") {
        return None;
    }
    let named = matches!(key, "escape" | "tab" | "enter" | "space" | "backspace" | "delete"
        | "insert" | "home" | "end" | "pageup" | "pagedown" | "up" | "down" | "left" | "right"
        | "printscreen" | "pause");
    (named || key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric()).then(|| (stroke, keys.shown()))
}

pub(crate) fn local_keys<'a>(keys: impl Iterator<Item = (usize, &'a str)>, answers: &mut [AnswerKey]) {
    let mut seen = HashMap::new();
    for (index, text) in keys {
        let Some((stroke, shown)) = local_key(text) else {
            answers[index] = AnswerKey::Unavailable;
            continue;
        };
        if let Some(other) = seen.insert(stroke, index) {
            answers[other] = AnswerKey::Conflict;
            answers[index] = AnswerKey::Conflict;
        } else {
            answers[index] = AnswerKey::Window(shown);
        }
    }
}
