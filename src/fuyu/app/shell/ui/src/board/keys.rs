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

use super::Board;
use crate::island::now;

const REST_MS: f64 = 420.0;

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
        if self.menu().is_none_or(|menu| menu.read(cx).is_open()) {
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
            return is_bare && self.carrying_key(key, cx);
        }
        let asks = key == "f10" && held.shift || matches!(key, "menu" | "contextmenu" | "apps");
        if is_bare && asks {
            let place = self.place_of_menu();
            let id = self.at.clone();
            self.open_menu(id.as_deref(), place, window, cx);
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
                    ("delete" | "backspace", false) => self.remove(&id, cx),
                    ("space", false) if !event.is_held => self.next_size(&id, cx),
                    ("enter", false) => {
                        let place = self.place_of_menu();
                        self.open_menu(Some(&id), place, window, cx);
                    }
                    _ => return false,
                }
            }
        }
        true
    }

    fn place_of_menu(&self) -> Bounds<Pixels> {
        let scale = self.grid().scale;
        let found = self.at.as_ref().and_then(|id| {
            let spot = self.spots.get(id)?;
            let index = self.layout.index(id)?;
            let frame = self.plan().cells[index].frame();
            Some((
                spot.left,
                spot.top - self.down,
                frame.width * scale,
                frame.height * scale,
            ))
        });
        let middle = (self.room.width / 2.0, self.room.height / 2.0, 1.0, 1.0);
        let (left, top, width, height) = found.unwrap_or(middle);
        Bounds::new(
            self.origin + point(px(left as f32), px(top as f32)),
            size(px(width as f32), px(height as f32)),
        )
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
        if self.pages() < 2 {
            return;
        }
        cx.stop_propagation();
        if time < self.rests_until {
            return;
        }
        let step = self
            .wheel
            .feed(scroll, f64::from(window.scale_factor()), time);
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
