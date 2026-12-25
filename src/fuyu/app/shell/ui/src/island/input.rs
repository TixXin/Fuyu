use app_kit::badge::with_digit;
use app_shell_core::{
    open::session::OpenedBy,
    pages::{
        keys::{Focus, Held, KeyAction, KeyPress, action, escape_closes},
        layout::Step,
        shortcut::{pressed_cycle, pressed_digit},
    },
};
use gpui::{Context, KeyDownEvent, ScrollDelta, ScrollEvent, Window, point, px};

use super::{Island, now};

const LEAF: f32 = 0.85;

impl Island {
    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
            composing: false,
            handled: false,
        };
        if !self.is_open() {
            let focus = match window.focused(cx) {
                Some(_) => Focus::Pressable,
                None => Focus::Nothing,
            };
            if self.shows_peek() {
                if escape_closes(&press, false)
                    || (self.settings.arrow_keys && !modifiers.modified() && press.key == "up")
                {
                    cx.stop_propagation();
                    self.dismiss_peek(window, cx);
                    return;
                }
                if self.settings.arrow_keys
                    && !modifiers.modified()
                    && !press.repeat
                    && matches!(press.key, "left" | "right")
                {
                    cx.stop_propagation();
                    self.step_peek(press.key == "right", window, cx);
                    return;
                }
            }
            if escape_closes(&press, false) && self.listing {
                cx.stop_propagation();
                self.listing = false;
                self.changed(window, cx);
            } else if self.settings.arrow_keys && action(&press, false, focus).is_some() {
                cx.stop_propagation();
                self.unfold(OpenedBy::Shortcut, window, cx);
            }
            return;
        }
        if escape_closes(&press, false) {
            cx.stop_propagation();
            if !press.repeat && !self.page_takes_escape(cx) {
                self.fold(window, cx);
            }
            return;
        }
        let digit = pressed_digit(press.key, held, press.repeat, &self.settings.digits)
            .and_then(|digit| self.book().for_digit(digit))
            .map(str::to_owned);
        if let Some(page) = digit {
            cx.stop_propagation();
            self.go(&page, window, cx);
            return;
        }
        let (next, previous) = (&self.settings.next, &self.settings.previous);
        let cycled = pressed_cycle(press.key, held, press.repeat, next, previous);
        let plain = action(&press, true, Focus::Nothing)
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
        if let Some(step) = cycled.or(turned) {
            cx.stop_propagation();
            self.step(step == Step::Forward, window, cx);
        } else if !modifiers.modified() && self.leaf(press.key, cx) {
            cx.stop_propagation();
        }
    }

    fn page_takes_escape(&self, cx: &mut Context<Self>) -> bool {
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
        self.touched(cx);
        if self.peek_scrolled(event, window, cx) {
            return;
        }
        self.bar_scrolled(event, window, cx);
        let ScrollDelta::Pixels(delta) = event.delta else {
            return;
        };
        if !self.is_open() || !self.settings.swipe {
            return;
        }
        let (x, y) = (f64::from(f32::from(delta.x)), f64::from(f32::from(delta.y)));
        if let Some(step) = self.swipe.feed(-x, -y, now(cx)) {
            self.step(step == Step::Forward, window, cx);
        }
    }
}
