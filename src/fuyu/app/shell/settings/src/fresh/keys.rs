use app_kit::{Keys, input::EditorFocus};
use gpui::{App, Context, Global, KeyBinding, KeyDownEvent, Modifiers, SharedString, Window};

use super::{FreshSettings, pages};
use crate::CloseWindow;

pub(super) const CONTEXT: &str = "FreshSettings";

pub(super) const FIND: &str = "Ctrl+F";
pub(super) const SIDE: &str = "Ctrl+B";
pub(super) const BACK: &str = if cfg!(target_os = "macos") { "Ctrl+[" } else { "Alt+Left" };
pub(super) const AHEAD: &str = if cfg!(target_os = "macos") { "Ctrl+]" } else { "Alt+Right" };

struct Bound;

impl Global for Bound {}

pub(super) fn bind(cx: &mut App) {
    if cfg!(target_os = "macos") || cx.has_global::<Bound>() {
        return;
    }
    cx.set_global(Bound);
    cx.bind_keys([KeyBinding::new("ctrl-w", CloseWindow, Some(CONTEXT))]);
}

pub(super) fn turn(key: &str, held: Modifiers, focus: EditorFocus, is_mac: bool) -> Option<bool> {
    if held.number_of_modifiers() != 1 {
        return None;
    }
    let moves_the_caret = is_mac && !matches!(focus, EditorFocus::Floor | EditorFocus::Control);
    match key {
        "[" | "]" if is_mac && held.platform => Some(key == "["),
        "left" | "right" if held.alt && !moves_the_caret => Some(key == "left"),
        _ => None,
    }
}

pub(super) fn drawn(keys: &str) -> SharedString {
    Keys::in_window(keys).shown()
}

fn place(key: &str) -> Option<usize> {
    let digit: usize = key.parse().ok()?;
    digit.checked_sub(1)
}

impl FreshSettings {
    pub(super) fn window_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (key, held) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        let command = if cfg!(target_os = "macos") { held.platform } else { held.control };
        if !command || held.number_of_modifiers() != 1 || event.is_held {
            return false;
        }
        match key {
            "f" => self.look_for(window, cx),
            "b" => self.sides.update(cx, |sides, cx| sides.toggle(cx)),
            _ => {
                let Some(page) = place(key).and_then(|at| pages::visible(&self.panels.layout.menu, &self.known.facts).nth(at)) else { return false };
                self.land(window, cx);
                self.enter(page.0.into(), window, cx);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use app_kit::input::EditorFocus;
    use gpui::Modifiers;

    use super::{place, turn};

    #[test]
    fn digits_count_the_pages_from_one() {
        assert_eq!(["1", "8", "0", "b"].map(place), [Some(0), Some(7), None, None]);
    }

    #[test]
    fn brackets_turn_pages_only_with_the_command_key_of_a_mac() {
        let command = Modifiers { platform: true, ..Modifiers::default() };
        let both = Modifiers { alt: true, ..command };
        for focus in [EditorFocus::Floor, EditorFocus::Filled] {
            assert_eq!(["[", "]"].map(|key| turn(key, command, focus, true)), [Some(true), Some(false)]);
            assert_eq!(["[", "]"].map(|key| turn(key, command, focus, false)), [None, None]);
            assert_eq!(["[", "]"].map(|key| turn(key, both, focus, true)), [None, None]);
        }
    }

    #[test]
    fn option_and_an_arrow_stay_with_the_caret_while_typing_on_a_mac() {
        let alt = Modifiers { alt: true, ..Modifiers::default() };
        let turns = |focus, is_mac| ["left", "right"].map(|key| turn(key, alt, focus, is_mac));
        for focus in [EditorFocus::Floor, EditorFocus::Control] {
            assert_eq!(turns(focus, true), [Some(true), Some(false)]);
        }
        for focus in [EditorFocus::Empty, EditorFocus::Filled, EditorFocus::Arrows, EditorFocus::Composing] {
            assert_eq!(turns(focus, true), [None, None]);
            assert_eq!(turns(focus, false), [Some(true), Some(false)]);
        }
    }
}
