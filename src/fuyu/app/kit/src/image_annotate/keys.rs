use gpui::{Keystroke, SharedString};

use super::toolbar::Act;
use crate::shortcut::{Keys, read};

const UNDO: [&str; 1] = ["Ctrl+Z"];
const REDO: [&str; 3] = if cfg!(target_os = "macos") { ["Ctrl+Shift+Z", "Ctrl+Y", "Ctrl+Shift+Y"] } else { ["Ctrl+Y", "Ctrl+Shift+Z", "Ctrl+Shift+Y"] };

fn meant(all: &[&str], pressed: &Keystroke) -> bool {
    all.iter().filter_map(|keys| read(keys)).any(|keys| keys.key == pressed.key && keys.modifiers.shift == pressed.modifiers.shift)
}

pub(crate) fn step(pressed: &Keystroke) -> Option<Act> {
    let held = pressed.modifiers;
    if !(held.control || held.platform) {
        return None;
    }
    if meant(&UNDO, pressed) {
        return Some(Act::Undo);
    }
    meant(&REDO, pressed).then_some(Act::Redo)
}

pub(super) fn undo() -> SharedString {
    Keys::in_window(UNDO[0]).shown()
}

pub(super) fn redo() -> SharedString {
    Keys::in_window(REDO[0]).shown()
}

pub(crate) fn both() -> String {
    let held = |keys: &str| read(keys).map(|keys| keys.modifiers);
    let last = Keys::in_window(REDO[0]).caps().pop().unwrap_or_default();
    if held(UNDO[0]) == held(REDO[0]) { format!("{} / {last}", undo()) } else { format!("{} / {}", undo(), redo()) }
}

pub(crate) fn of_button(stroke: &str) -> String {
    let keys = Keys::in_window(&stroke.replace('-', "+"));
    if cfg!(target_os = "macos") { keys.shown().to_string() } else { keys.caps().join("+") }
}
