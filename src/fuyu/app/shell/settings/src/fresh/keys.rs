use app_kit::Keys;
use gpui::{Context, KeyDownEvent, SharedString, Window};

use super::FreshSettings;

pub(super) const FIND: &str = "Ctrl+F";
pub(super) const SIDE: &str = "Ctrl+B";
pub(super) const BACK: &str = if cfg!(target_os = "macos") { "Ctrl+[" } else { "Alt+Left" };
pub(super) const AHEAD: &str = if cfg!(target_os = "macos") { "Ctrl+]" } else { "Alt+Right" };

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
                let Some(page) = place(key).and_then(|at| self.panels.layout.menu.get(at)).cloned() else { return false };
                self.land(window, cx);
                self.enter(page.into(), window, cx);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn digits_count_the_pages_from_one() {
        assert_eq!(["1", "8", "0", "b"].map(place), [Some(0), Some(7), None, None]);
    }
}
