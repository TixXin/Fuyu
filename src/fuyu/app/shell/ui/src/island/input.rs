mod covered;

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

use super::{Island, more::{More, Press}};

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

    fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.route_key(event, false, window, cx);
    }

    fn route_key(
        &mut self,
        event: &KeyDownEvent,
        covered: bool,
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
            handled: covered && (window.default_prevented() || event.prefer_character_input),
        };
        if press.composing || press.handled {
            return;
        }
        if escape_closes(&press, false) && (self.popups.is_open() || self.shown.asking.is_some() || self.resize.menu) {
            cx.stop_propagation();
            if !press.repeat {
                self.dismiss_overlay(window, cx);
            }
            return;
        }
        if !self.is_open() {
            if escape_closes(&press, false) && self.has_pulled_tag() {
                cx.stop_propagation();
                self.fold_tag();
                self.changed(window, cx);
                return;
            }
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
            if !covered && !press.repeat && !self.back_one_layer(window, cx) {
                self.fold(window, cx);
            }
            return;
        }
        let overlay = self.popups.is_open() || self.resize.menu;
        let digit = pressed_digit(press.key, held, press.repeat, &self.settings.digits)
            .and_then(|digit| self.book().for_digit(digit))
            .map(str::to_owned);
        if !self.resizing() && !overlay && let Some(page) = digit {
            cx.stop_propagation();
            self.go(&page, window, cx);
            return;
        }
        let (next, previous) = (&self.settings.next, &self.settings.previous);
        let cycled = pressed_cycle(press.key, held, press.repeat, next, previous);
        let plain = action(&press, true, focus)
            .filter(|_| self.settings.arrow_keys && press.key != "tab");
        if !overlay && plain == Some(KeyAction::Collapse) {
            cx.stop_propagation();
            if covered {
                self.card_up(window, cx);
            } else if !self.back_to_top(cx) {
                self.fold(window, cx);
            }
            return;
        }
        let turned = match plain {
            Some(KeyAction::Turn(step)) => Some(step),
            _ => None,
        };
        if !self.resizing() && !overlay && let Some(step) = cycled.or(turned) {
            cx.stop_propagation();
            self.step(step == Step::Forward, window, cx);
        } else if !overlay
            && !matches!(focus, Focus::FilledText | Focus::ArrowOwner)
            && !modifiers.modified()
            && matches!(press.key, "pageup" | "pagedown")
        {
            cx.stop_propagation();
            if !covered {
                Self::leaf(&self.scroll, press.key, cx);
            } else if !press.repeat {
                self.leaf_card(press.key, cx);
            }
        }
    }

    pub(super) fn back_one_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.dismiss_overlay(window, cx) || self.back_from_page(cx)
    }

    pub(super) fn dismiss_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.popups.dismiss(window, cx) {
            self.observe_card_input(window, cx);
            return true;
        }
        if self.resize.menu {
            self.observe_card_input(window, cx);
            self.resize.close_menu();
            self.observe_card_input(window, cx);
        } else if self.shown.asking.take().is_none() {
            return false;
        }
        cx.notify();
        true
    }

    pub(super) fn back_from_page(&self, cx: &mut Context<Self>) -> bool {
        let page = self.seen.as_ref();
        page.is_some_and(|page| self.host.escape(page, cx))
    }

    fn leaf(scroll: &gpui::ScrollHandle, key: &str, cx: &mut Context<Self>) {
        let share = if key == "pagedown" { -LEAF } else { LEAF };
        let (at, most) = (scroll.offset(), scroll.max_offset().y);
        let down = at.y + scroll.bounds().size.height * share;
        scroll.set_offset(point(at.x, down.clamp(-most, px(0.0))));
        cx.notify();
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
        if !self.is_open() || event.modifiers.modified() {
            return;
        }
        let (x, y) = (f64::from(f32::from(delta.x)), f64::from(f32::from(delta.y)));
        self.page_swipe(-x, -y, event.touch_phase, window, cx);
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
