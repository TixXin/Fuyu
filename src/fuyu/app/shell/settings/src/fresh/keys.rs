use app_kit::{
    Keys, Radius, Size, Theme, Tone,
    badge::{Badge, BadgeKind},
    text::Text,
};
use gpui::{AnyElement, Context, IntoElement, KeyDownEvent, ParentElement, SharedString, Styled, Window, div, prelude::FluentBuilder};

use super::{FreshSettings, body::headed};
use crate::Word;

pub(super) const FIND: &str = "Ctrl+F";
pub(super) const SIDE: &str = "Ctrl+B";
const UNDO: &str = "Ctrl+Z";
pub(super) const BACK: &str = if cfg!(target_os = "macos") { "Ctrl+[" } else { "Alt+Left" };
pub(super) const AHEAD: &str = if cfg!(target_os = "macos") { "Ctrl+]" } else { "Alt+Right" };
const UP: &str = "Escape";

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

    pub(super) fn keys_card(&self, theme: &Theme) -> AnyElement {
        let lang = theme.lang;
        let cap = |keys: &str| Badge::new(BadgeKind::Key(drawn(keys))).paint(Tone::Dim).into_any_element();
        let last = self.panels.layout.menu.len().min(9);
        let rows = [
            (Word::KeysFind, vec![cap(FIND)]),
            (Word::KeysPages, vec![
                cap("Ctrl+1"),
                Text::plain("to", Word::KeysTo.shared(lang)).size(Size::S).paint(Tone::Dim).into_any_element(),
                cap(&format!("Ctrl+{last}")),
            ]),
            (Word::KeysSide, vec![cap(SIDE)]),
            (Word::KeysBack, vec![
                cap(BACK),
                Text::plain("or", "/").size(Size::S).paint(Tone::Dim).into_any_element(),
                cap(AHEAD),
            ]),
            (Word::KeysUp, vec![cap(UP)]),
            (Word::KeysUndo, vec![cap(UNDO)]),
        ];
        let rows = rows.into_iter().enumerate().map(|(at, (word, keys))| {
            div().w_full().min_h(theme.control_height(Size::L)).px(theme.space(Size::L)).py(theme.space(Size::S))
                .when(at > 0, |row| row.border_t_1().border_color(theme.colors.line))
                .flex().items_center().gap(theme.space(Size::M))
                .child(div().flex_1().min_w_0().child(word.shared(lang)))
                .child(div().flex_none().flex().items_center().gap(theme.space(Size::S)).children(keys))
        });
        let card = div().w_full().flex().flex_col().rounded(theme.radius(Radius::Large)).bg(theme.colors.card).children(rows);
        headed(Word::KeysHere.shared(lang), card, theme)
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
