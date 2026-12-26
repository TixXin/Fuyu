use app_kit::{
    badge::Keys,
    context_menu::{MenuGroup, MenuItem, MenuPicked, MenuSpec},
};
use app_shell_native::Point;
use gpui::{
    Bounds, Context, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent,
    ScrollDelta, ScrollEvent, Window, point, px,
};

use super::{Pin, PinDeed, Room, rules};
use crate::window::closes_a_window;

const MENU: (f32, f32) = (300.0, 300.0);
const NOTCH: f32 = 40.0;

#[derive(Clone, Copy)]
pub(super) struct Drag {
    from: Point,
    origin: Point,
    moved: bool,
}

fn spec(name: &str, groups: Vec<MenuGroup>) -> MenuSpec {
    MenuSpec::new(name.to_owned(), groups)
}

fn chooses(keys: &str, pressed: &Keystroke) -> bool {
    spec(
        "",
        vec![MenuGroup::new(vec![
            MenuItem::new("key", "").shortcut(keys.to_owned()),
        ])],
    )
    .meant(pressed)
    .is_some()
}

impl Pin {
    fn resting(&self) -> bool {
        self.through || self.hidden || self.annotating()
    }

    pub(super) fn press(
        &mut self,
        _: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.resting() {
            return;
        }
        let Some(at) = (self.eyes.cursor)() else {
            return;
        };
        let now = (cx.background_executor().now().duration_since(self.born), at);
        if self
            .pressed
            .is_some_and(|before| rules::is_twice(before, now, self.unit))
        {
            (self.pressed, self.drag) = (None, None);
            self.folded = !self.folded;
            self.reach();
            self.apply(window, cx);
            self.load(window, cx);
            self.settle(window, cx);
            return;
        }
        self.pressed = Some(now);
        self.drag = Some(Drag {
            from: at,
            origin: self.origin,
            moved: false,
        });
    }

    pub(super) fn drag_on(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut drag) = self.drag else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.release(window, cx);
            return;
        }
        let Some(at) = (self.eyes.cursor)() else {
            return;
        };
        let origin = Point {
            x: drag.origin.x + at.x - drag.from.x,
            y: drag.origin.y + at.y - drag.from.y,
        };
        if origin != self.origin {
            drag.moved = true;
            self.drag = Some(drag);
            self.origin = origin;
            self.apply(window, cx);
        }
    }

    pub(super) fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.take().is_some_and(|drag| drag.moved) {
            self.pressed = None;
            let resized = self.bound();
            if self.reach() || resized {
                self.apply(window, cx);
            }
            self.settle(window, cx);
        }
    }

    pub(super) fn wheel(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        if self.resting() || self.folded || self.menu.read(cx).is_open() {
            return;
        }
        let turned = match event.delta {
            ScrollDelta::Lines(lines) => {
                let along = if lines.y == 0.0 { lines.x } else { lines.y };
                (along != 0.0).then_some(along > 0.0)
            }
            ScrollDelta::Pixels(pixels) => {
                self.wheeled += f32::from(pixels.y);
                let full = self.wheeled.abs() >= NOTCH;
                let up = self.wheeled > 0.0;
                if full {
                    self.wheeled = 0.0;
                }
                full.then_some(up)
            }
        };
        let Some(up) = turned else { return };
        if event.modifiers.control || cfg!(target_os = "macos") && event.modifiers.platform {
            self.opacity = rules::next_opacity(self.opacity, up);
            cx.notify();
        } else {
            let before = self.shown();
            self.zoom = rules::next_zoom(self.scaled(), up).min(self.most);
            let about = (self.eyes.cursor)().unwrap_or(Point {
                x: before.left + before.width() / 2,
                y: before.top + before.height() / 2,
            });
            self.origin = rules::zoomed(before, about, self.size());
            self.apply(window, cx);
        }
        self.settle(window, cx);
    }

    pub(super) fn ask_menu(
        &mut self,
        _: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        if self.resting() || self.entries.is_empty() {
            return;
        }
        (self.drag, self.pressed) = (None, None);
        let at = (self.eyes.cursor)().unwrap_or(self.origin);
        let box_size = (
            rules::whole(MENU.0 * self.unit),
            rules::whole(MENU.1 * self.unit),
        );
        let room = rules::menu_room(at, box_size, &(self.eyes.screens)());
        self.room = Some(Room::Menu(room));
        self.apply(window, cx);
        let (frame, per) = (self.frame(), self.per(window));
        let place = Bounds::new(
            point(
                px((at.x - frame.left) as f32 / per),
                px((at.y - frame.top) as f32 / per),
            ),
            gpui::Size::default(),
        );
        let mut groups = vec![Vec::new()];
        for entry in &self.entries {
            if entry.separated && groups.last().is_some_and(|group| !group.is_empty()) {
                groups.push(Vec::new());
            }
            let item = MenuItem::new(entry.id.clone(), entry.label.clone())
                .shortcut(entry.keys.first().map(|keys| Keys::in_window(keys).shown()).unwrap_or_default())
                .disabled(entry.disabled);
            if let Some(group) = groups.last_mut() {
                group.push(item);
            }
        }
        let spec = spec(&self.name, groups.into_iter().map(MenuGroup::new).collect());
        self.menu
            .update(cx, |menu, cx| menu.open(spec, place, window, cx));
    }

    pub(super) fn picked(&mut self, picked: &MenuPicked, cx: &mut Context<Self>) {
        cx.emit(PinDeed::Chosen(picked.0.to_string()));
    }

    pub(super) fn shut_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu.update(cx, |menu, cx| menu.close(window, cx));
    }

    pub(super) fn menu_gone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.menu.read(cx).is_open() && matches!(self.room, Some(Room::Menu(_))) {
            self.room = None;
            self.apply(window, cx);
        }
    }

    pub(super) fn back_out(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stroke = &event.keystroke;
        if stroke.key == "escape" && !stroke.modifiers.modified() && self.menu.read(cx).is_open() {
            cx.stop_propagation();
            self.shut_menu(window, cx);
        }
        if closes_a_window(stroke) && !self.resting() {
            cx.stop_propagation();
            if !event.is_held {
                cx.emit(PinDeed::Closed);
            }
        }
    }

    pub(super) fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.resting() || self.menu.read(cx).is_open() {
            return;
        }
        let stroke = &event.keystroke;
        let found = self
            .entries
            .iter()
            .find(|entry| !entry.disabled && entry.keys.iter().any(|keys| chooses(keys, stroke)));
        if let Some(entry) = found {
            cx.stop_propagation();
            if !event.is_held {
                cx.emit(PinDeed::Chosen(entry.id.clone()));
            }
        }
    }
}
