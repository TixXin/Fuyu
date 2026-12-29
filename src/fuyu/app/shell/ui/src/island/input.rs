use app_kit::{badge::with_digit, input::{EditorFocus, editor_focus}};
use app_shell_core::{
    open::session::OpenedBy,
    pages::{
        keys::{Focus, Held, KeyAction, KeyPress, action, escape_closes},
        layout::Step,
        shortcut::{pressed_cycle, pressed_digit},
    },
};
use gpui::{Context, KeyDownEvent, KeyUpEvent, ScrollDelta, ScrollEvent, Window, point, px};

use super::{Island, more::{More, Press}, now};

const LEAF: f32 = 0.85;

impl Island {
    pub(super) fn more_key_down(
        &mut self,
        more: &More,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.accepts_more(window) {
            return;
        }
        let key = event.keystroke.key.as_str();
        if !matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control)
            || event.keystroke.modifiers.modified()
            || !matches!(key, "escape" | "up" | "down" | "home" | "end" | "enter" | "space")
        {
            more.cancel_press(cx);
            return;
        }
        cx.stop_propagation();
        if event.is_held {
            return;
        }
        if key == "escape" {
            more.escape(self, window, cx);
            return;
        }
        more.navigate(self, key, window, cx);
        cx.notify();
    }

    pub(super) fn more_key_up(
        &mut self,
        more: &More,
        event: &KeyUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let press = match event.keystroke.key.as_str() {
            "enter" => Press::Enter,
            "space" => Press::Space,
            _ => return,
        };
        if !self.accepts_more(window) || event.keystroke.modifiers.modified()
            || !matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control)
        {
            more.cancel_press(cx);
            return;
        }
        cx.stop_propagation();
        more.release(self, press, window, cx);
    }

    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_hidden() {
            return;
        }
        let editor = editor_focus(window, cx);
        let focus = match editor {
            EditorFocus::Empty => Focus::EmptyText,
            EditorFocus::Filled | EditorFocus::Composing => Focus::FilledText,
            EditorFocus::Arrows => Focus::ArrowOwner,
            EditorFocus::Control => Focus::Pressable,
            EditorFocus::Floor => Focus::Nothing,
        };
        let pressed = with_digit(&event.keystroke, cx);
        let modifiers = pressed.modifiers;
        let held = Held {
            ctrl: modifiers.control,
            alt: modifiers.alt,
            shift: modifiers.shift,
            win: modifiers.platform,
        };
        let press = KeyPress {
            key: &pressed.key,
            held,
            repeat: event.is_held,
            composing: editor == EditorFocus::Composing,
            handled: false,
        };
        if press.composing {
            return;
        }
        if escape_closes(&press, false) && (self.popups.is_open() || self.shown.asking.is_some() || self.resize.menu) {
            cx.stop_propagation();
            if !press.repeat {
                self.back_one_layer(window, cx);
            }
            return;
        }
        if !self.is_open() {
            if self.listing {
                return;
            }
            if self.shows_peek() {
                let arrows = self.settings.arrow_keys && !modifiers.modified() && !matches!(focus, Focus::FilledText | Focus::ArrowOwner);
                let escape = escape_closes(&press, false);
                if escape || (arrows && press.key == "up") {
                    cx.stop_propagation();
                    if !escape || !press.repeat {
                        self.dismiss_peek(window, cx);
                    }
                    return;
                }
                if arrows
                    && !press.repeat
                    && matches!(press.key, "left" | "right")
                {
                    cx.stop_propagation();
                    self.step_peek(press.key == "right", window, cx);
                    return;
                }
            }
            if self.settings.arrow_keys && action(&press, false, focus).is_some() {
                cx.stop_propagation();
                self.unfold(OpenedBy::Shortcut, window, cx);
            }
            return;
        }
        if escape_closes(&press, false) {
            cx.stop_propagation();
            if !press.repeat && !self.back_one_layer(window, cx) {
                self.fold(window, cx);
            }
            return;
        }
        let digit = pressed_digit(press.key, held, press.repeat, &self.settings.digits)
            .and_then(|digit| self.book().for_digit(digit))
            .map(str::to_owned);
        if !self.resizing() && let Some(page) = digit {
            cx.stop_propagation();
            self.go(&page, window, cx);
            return;
        }
        let (next, previous) = (&self.settings.next, &self.settings.previous);
        let cycled = pressed_cycle(press.key, held, press.repeat, next, previous);
        let plain = action(&press, true, focus)
            .filter(|_| self.settings.arrow_keys && press.key != "tab");
        if plain == Some(KeyAction::Collapse) {
            cx.stop_propagation();
            if !self.back_to_top(cx) {
                self.fold(window, cx);
            }
            return;
        }
        let turned = match plain {
            Some(KeyAction::Turn(step)) => Some(step),
            _ => None,
        };
        if !self.resizing() && let Some(step) = cycled.or(turned) {
            cx.stop_propagation();
            self.step(step == Step::Forward, window, cx);
        } else if !matches!(focus, Focus::FilledText | Focus::ArrowOwner) && !modifiers.modified() && self.leaf(press.key, cx) {
            cx.stop_propagation();
        }
    }

    pub(super) fn back_one_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.dismiss_overlay(window, cx) || self.back_from_page(cx)
    }

    pub(super) fn dismiss_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.popups.dismiss(window, cx) {
            return true;
        }
        if std::mem::take(&mut self.resize.menu) || self.shown.asking.take().is_some() {
            cx.notify();
            return true;
        }
        false
    }

    pub(super) fn back_from_page(&self, cx: &mut Context<Self>) -> bool {
        let page = self.seen.as_ref();
        page.is_some_and(|page| self.host.escape(page, cx))
    }

    fn leaf(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let share = match key {
            "pagedown" => -LEAF,
            "pageup" => LEAF,
            _ => return false,
        };
        let (at, most) = (self.scroll.offset(), self.scroll.max_offset().y);
        let down = at.y + self.scroll.bounds().size.height * share;
        self.scroll
            .set_offset(point(at.x, down.clamp(-most, px(0.0))));
        cx.notify();
        true
    }

    pub(super) fn scrolled(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_hidden() {
            return;
        }
        self.touched(cx);
        if self.lists_more() {
            cx.stop_propagation();
            return;
        }
        if self.peek_scrolled(event, window, cx) {
            return;
        }
        if self.page_wheel(event, false, window, cx) {
            return;
        }
        self.bar_scrolled(event, window, cx);
        let ScrollDelta::Pixels(delta) = event.delta else {
            return;
        };
        if !self.is_open() || !self.settings.swipe || event.modifiers.modified() {
            return;
        }
        let (x, y) = (f64::from(f32::from(delta.x)), f64::from(f32::from(delta.y)));
        if self.resizing() {
            self.swipe.track_inertia(-x, now(cx));
        } else if let Some(step) = self.swipe.feed(-x, -y, now(cx)) {
            self.step(step == Step::Forward, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{bench, page};

    #[gpui::test]
    fn a_bubbled_arrow_does_not_turn_away_from_a_filled_editor(cx: &mut gpui::TestAppContext) {
        let mut bench = bench(cx);
        bench.ask(|island, window, cx| {
            island.set_pages(vec![page("box"), page("b")], cx);
            island.unfold(OpenedBy::Click, window, cx);
            island.go("box", window, cx);
        });
        bench.wait(1000);
        bench.cx.simulate_input("a");
        bench.ask(|island, window, cx| {
            let event = KeyDownEvent { keystroke: gpui::Keystroke::parse("right").unwrap(), is_held: false, prefer_character_input: false };
            island.key_down(&event, window, cx);
        });
        assert_eq!(bench.active().as_deref(), Some("box"));
    }
}
