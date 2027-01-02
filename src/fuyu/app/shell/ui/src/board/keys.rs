use app_kit::{
    Theme,
    input::{EditorFocus, editor_focus},
};
use app_shell_core::{
    board::plan::Way,
    pages::{
        layout::Step,
        wheel::{Scroll, Wheel},
    },
};
use gpui::{
    Bounds, Context, KeyDownEvent, Pixels, ScrollDelta, ScrollEvent, Window, point, px, size,
};

use super::{Board, Mode, words::unseen};
use crate::island::now;

const REST_MS: f64 = 420.0;

struct KeyTarget {
    place: Bounds<Pixels>,
    was_visible: bool,
}

fn way(key: &str) -> Option<Way> {
    Some(match key {
        "left" => Way::Left,
        "right" => Way::Right,
        "up" => Way::Up,
        "down" => Way::Down,
        _ => return None,
    })
}

impl Board {
    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_shown
            || !matches!(&self.mode, Mode::Island { bound, .. } if *bound == window.window_handle())
            || self.menu().is_none_or(|menu| menu.read(cx).is_open())
            || event.prefer_character_input
            || window.default_prevented()
            || !matches!(editor_focus(window, cx), EditorFocus::Control | EditorFocus::Floor)
        {
            return;
        }
        if self.key(event, window, cx) {
            cx.stop_propagation();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let stroke = &event.keystroke;
        let held = stroke.modifiers;
        let key = stroke.key.as_str();
        let is_bare = !held.control && !held.alt && !held.platform;
        if event.is_held && is_bare && matches!(key, "delete" | "backspace") {
            return self.is_editing && self.focus.is_focused(window);
        }
        if self.hand.carry.is_some() {
            if is_bare && key == "escape" {
                self.await_paint(window, cx);
            }
            return is_bare && self.carrying_key(key, cx);
        }
        let asks = key == "f10" && held.shift || matches!(key, "menu" | "contextmenu" | "apps");
        if is_bare && asks && !event.is_held {
            if self.focus.is_focused(window) {
                self.keyboard_menu(window, cx);
                return true;
            }
            let Some(target) = self.focused_card(window, cx) else {
                return false;
            };
            if !target.current(self) || !self.card_visible(target.index(), window, cx) {
                return false;
            }
            let place = target.place(self);
            self.open_menu(Some(target), place, window, cx);
            return true;
        }
        if is_bare && matches!(key, "pageup" | "pagedown") {
            let far = self.view_height() * if key == "pageup" { -1.0 } else { 1.0 };
            if self.scroll_by(far, cx) {
                return true;
            }
        }
        if is_bare && matches!(key, "pageup" | "pagedown") && self.pages() > 1 {
            let page = if key == "pageup" {
                self.page.saturating_sub(1)
            } else {
                self.page + 1
            };
            self.turn_to(page, cx);
            return true;
        }
        if is_bare && key == "f2" && !self.is_editing {
            self.edit(true, cx);
            window.focus(&self.focus, cx);
            return true;
        }
        self.is_editing && self.editing_key(event, window, cx)
    }

    fn carrying_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match key {
            "escape" => self.cancel(cx),
            "left" => self.carry_to(self.page.saturating_sub(1), cx),
            "right" => self.carry_to(self.page + 1, cx),
            digit => match digit.parse::<usize>() {
                Ok(page @ 1..=9) => self.carry_to(page - 1, cx),
                _ => return false,
            },
        }
        true
    }

    fn editing_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let stroke = &event.keystroke;
        let held = stroke.modifiers;
        let key = stroke.key.as_str();
        let is_undo = held.secondary(cx) && !held.shift && !held.alt && key == "z";
        if is_undo {
            if !self.past.is_empty() {
                self.await_paint(window, cx);
            }
            self.undo(cx);
            return true;
        }
        if held.control || held.platform {
            return false;
        }
        if key == "escape" && !held.alt {
            self.edit(false, cx);
            return true;
        }
        if let Some(way) = way(key).filter(|_| !held.alt) {
            window.focus(&self.focus, cx);
            self.walk(way, cx);
            return true;
        }
        if !self.focus.is_focused(window) {
            return false;
        }
        match (key, held.alt) {
            ("home", false) => self.stand(Some(0), cx),
            ("end", false) => self.stand(self.layout.items.len().checked_sub(1), cx),
            _ => {
                let Some(id) = self.at.clone() else {
                    return false;
                };
                match (key, held.alt) {
                    ("left" | "up", true) => self.nudge(&id, false, cx),
                    ("right" | "down", true) => self.nudge(&id, true, cx),
                    ("pageup", true) => self.send(&id, false, cx),
                    ("pagedown", true) => self.send(&id, true, cx),
                    ("delete" | "backspace", false) => {
                        if self.key_target(&id, window, cx).is_some_and(|card| card.was_visible) {
                            self.remove_seen(&id, cx);
                        }
                        self.await_paint(window, cx);
                    }
                    ("space", false) if !event.is_held => self.next_size(&id, cx),
                    ("enter", false) if !event.is_held => self.keyboard_menu(window, cx),
                    _ => return false,
                }
            }
        }
        true
    }

    fn remove_seen(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(at) = self.unseen_twin(id, cx) else {
            self.remove(id, cx);
            return;
        };
        let lang = Theme::of(cx).lang;
        self.said = unseen(&self.name_of(id), at + 1, self.layout.items.len(), lang);
        cx.notify();
    }

    fn unseen_twin(&self, id: &str, cx: &Context<Self>) -> Option<usize> {
        let piece = self.piece(id)?;
        if self.face_seen() && self.host.face_drawn(&piece, cx) {
            return None;
        }
        let name = self.name_of(id);
        let twin = self.layout.items.iter().any(|item| item.id != id && self.name_of(&item.id) == name);
        twin.then(|| self.layout.index(id)).flatten()
    }

    fn key_target(&mut self, id: &str, window: &Window, cx: &mut Context<Self>) -> Option<KeyTarget> {
        let index = self.layout.index(id)?;
        let plan = self.plan();
        let view = self.view_height();
        let here = plan.page_of(index) == self.page && self.room.width > 0.0 && view > 0.0;
        let was_visible = here && self.selection_visible(&plan, index, window, cx);
        if !was_visible {
            if here {
                self.reveal(&plan, index, cx);
            }
            self.glides.stop();
            self.spots.clear();
            self.said = self.describe_in(&self.layout, id, Theme::of(cx).lang);
            cx.notify();
        }
        if !here {
            return None;
        }
        let frame = plan.frame(index);
        let top = frame.top * plan.grid.scale;
        let height = frame.height * plan.grid.scale;
        let left = self.margin() + frame.left * plan.grid.scale;
        let y = (top - self.down).max(0.0);
        let bottom = (top + height - self.down).min(view);
        let place = Bounds::new(
            self.origin + point(px(left as f32), px(y as f32)),
            size(px((frame.width * plan.grid.scale) as f32), px((bottom - y) as f32)),
        );
        Some(KeyTarget { place, was_visible })
    }

    fn keyboard_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.at.as_deref().and_then(|id| self.menu_target(id));
        let place = if let Some(target) = &target {
            let Some(card) = self.key_target(target.id(), window, cx) else {
                return;
            };
            card.place
        } else {
            let room = self.board_room();
            let middle = point(px(room.width as f32 / 2.0), px(room.height as f32 / 2.0));
            Bounds::new(self.origin + middle, size(px(1.0), px(1.0)))
        };
        self.open_menu(target, place, window, cx);
    }

    pub(super) fn scrolled(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let held = event.modifiers;
        if self.is_picture() || held.control || held.alt || held.shift || held.platform {
            return;
        }
        if self.menu().is_some_and(|menu| menu.read(cx).is_open()) {
            cx.stop_propagation();
            return;
        }
        let scroll = match event.delta {
            ScrollDelta::Pixels(delta) => Scroll::Pixels {
                x: -f64::from(f32::from(delta.x)),
                y: -f64::from(f32::from(delta.y)),
            },
            ScrollDelta::Lines(delta) => Scroll::Lines {
                x: -f64::from(delta.x),
                y: -f64::from(delta.y),
            },
        };
        let time = now(cx);
        if scroll.is_down_or_up() && self.scroll_by(scroll.pixels(), cx) {
            cx.stop_propagation();
            self.wheel = Wheel::default();
            self.rests_until = time + REST_MS;
            return;
        }
        let pages = match &self.hand.carry {
            Some(carry) => carry.lifted.pages(self.grid()) + 1,
            None => self.pages(),
        };
        if pages < 2 {
            if self.is_editing {
                cx.stop_propagation();
            }
            return;
        }
        cx.stop_propagation();
        if time < self.rests_until {
            return;
        }
        let phase = crate::island::touch_phase(event.touch_phase);
        let step = self
            .wheel
            .feed_phase(scroll, phase, f64::from(window.scale_factor()), time);
        let page = match step {
            Some(Step::Back) => self.page.checked_sub(1),
            Some(Step::Forward) => Some(self.page + 1),
            None => None,
        };
        match page {
            Some(page) if self.hand.carry.is_some() => self.carry_to(page, cx),
            Some(page) => {
                let is_back = page < self.page;
                self.turn_to(page, cx);
                if is_back {
                    self.scroll_by(self.deepest(), cx);
                }
            }
            None => {}
        }
    }
}
