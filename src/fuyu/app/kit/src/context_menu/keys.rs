use gpui::{App, EntityInputHandler, Focusable, Global, KeyBinding, KeyDownEvent, Keystroke, NoAction, ScrollHandle, Window};

use super::{Binding, Open};

pub(super) const SEARCH: &str = "MenuSearch";

struct SearchKeys;

impl Global for SearchKeys {}

pub(super) fn bind_search(cx: &mut App) {
    if !cx.has_global::<SearchKeys>() {
        cx.set_global(SearchKeys);
        let alternate = if cfg!(target_os = "macos") { "cmd-enter" } else { "ctrl-enter" };
        cx.bind_keys(["up", "down", "escape", "enter", "shift-enter", alternate].map(|key| {
            KeyBinding::new(key, NoAction, Some("MenuSearch > Input"))
        }));
    }
}

pub(super) fn editing(stroke: &Keystroke) -> bool {
    let held = stroke.modifiers;
    !(held.control || held.alt || held.platform) || matches!(stroke.key.as_str(), "backspace" | "delete")
}

pub(super) fn protect(open: &Open, event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
    if event.prefer_character_input {
        return false;
    }
    let stroke = &event.keystroke;
    if matches!(stroke.key.as_str(), "delete" | "backspace" | "enter") {
        return true;
    }
    let reserved = stroke.key == "space" || match open.spec.binding(stroke, cfg!(target_os = "macos"), &open.spec.groups) {
        Binding::Blocked => true,
        Binding::Hit(item) => item.danger,
        Binding::Miss => false,
    };
    if !reserved {
        return false;
    }
    if editing(stroke) && let Some(search) = &open.search && search.focus_handle(cx).is_focused(window) {
        if search.read(cx).is_composing() {
            return false;
        }
        if let Some(text) = stroke.key_char.as_deref().filter(|text| !text.chars().any(char::is_control)) {
            search.update(cx, |search, cx| search.replace_text_in_range(None, text, window, cx));
        }
    }
    true
}

pub(super) fn visible(scroll: &ScrollHandle, at: usize) -> bool {
    let Some(row) = scroll.bounds_for_item(at) else {
        return false;
    };
    let viewport = scroll.bounds();
    let y = scroll.offset().y;
    row.top() + y >= viewport.top() && row.bottom() + y <= viewport.bottom()
}
