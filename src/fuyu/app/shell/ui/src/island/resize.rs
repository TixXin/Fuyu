use app_kit::{Radius, Size, Theme, button::Button, unit};
use app_shell_core::{
    bar::room::WidthMode,
    open::session::OpenedBy,
    pages::size::{MAX_HEIGHT, MAX_WIDTH, MIN_HEIGHT, MIN_WIDTH, PanelSize},
    place::{DRAG_HOLD, Edge, resize::{Handle, Limits, Pointer, Pull, bar_zone, height_detents, panel_presets, panel_zone, snap, snap_preset, width_detents}},
    settings::{BAR_FIXED_RANGE, BarResize, MIN_PANEL_HEIGHT},
};
use app_shell_native::Outline;
use gpui::{
    AnyElement, Context, CursorStyle, Div, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, Styled, Window, div, px,
};

use super::{Face, Island, now};
use crate::{SizeChange, words::Word};

#[derive(Default)]
pub(super) struct Resize {
    pull: Option<Drag>,
    alt: bool,
    pub menu: bool,
    pub released: bool,
}

struct Drag {
    pull: Pull,
    bar: bool,
    start: PanelSize,
    key: String,
    after: f64,
    change: Option<SizeChange>,
}

impl Resize {
    pub fn blocks_hover(&self) -> bool {
        self.pull.is_some() || self.menu
    }
}

fn cursor(handle: Handle, flipped: bool) -> CursorStyle {
    match handle.pointer(flipped) {
        Pointer::Sideways => CursorStyle::ResizeLeftRight,
        Pointer::Upright | Pointer::Move => CursorStyle::ResizeUpDown,
        Pointer::Falling => CursorStyle::ResizeUpLeftDownRight,
        Pointer::Rising => CursorStyle::ResizeUpRightDownLeft,
    }
}

impl Island {
    pub(crate) fn resizing(&self) -> bool {
        self.resize.pull.is_some()
    }

    pub(crate) fn reset_grip(&mut self) {
        self.resize = Resize::default();
    }

    pub(super) fn resize_alt(&mut self, alt: bool, cx: &mut Context<Self>) {
        if self.resize.alt != alt {
            self.resize.alt = alt;
            cx.notify();
        }
    }

    pub(super) fn size_key(&self) -> String {
        if self.settings.same_size_everywhere {
            self.book().listed().first().copied().unwrap_or_default().to_owned()
        } else {
            self.active.as_deref().unwrap_or_default().to_owned()
        }
    }

    fn limits(&self) -> (Limits, Limits) {
        let (w, h) = self.put.stage().work_room.unwrap_or((self.room.width, self.room.height));
        let scale = self.settings.expanded_scale;
        let low = if self.size_key().is_empty() { MIN_PANEL_HEIGHT } else { MIN_HEIGHT };
        let width = Limits { least: MIN_WIDTH, most: ((w - 56.0) / scale).floor().clamp(MIN_WIDTH, MAX_WIDTH) };
        let height = Limits { least: low, most: ((h - 32.0) / scale).floor().clamp(low, MAX_HEIGHT) };
        (width, height)
    }

    fn sized(&mut self, key: &str, size: PanelSize) -> SizeChange {
        if key.is_empty() {
            self.settings.panel = size;
            SizeChange::Panel(size)
        } else {
            self.settings.page_sizes.insert(key.to_owned(), size);
            SizeChange::Page(key.to_owned(), size)
        }
    }

    fn bar_handles(&self, alt: bool) -> bool {
        self.face == Face::Bar && self.put.stage().side().is_none() && self.lines.notch().is_none()
            && match self.settings.bar_resize {
                BarResize::Off => false,
                BarResize::Alt => alt,
                BarResize::Hover | BarResize::Hold => true,
            }
    }

    pub(super) fn over_bar_grip(&self) -> bool {
        if !self.bar_handles(self.resize.alt) {
            return false;
        }
        let (Some(shape), Some((x, y))) = (self.drawn, self.spot) else { return false };
        let point = (x - f64::from(shape.left), y - f64::from(shape.top));
        let size = (f64::from(shape.width), f64::from(shape.height));
        bar_zone(point, size).edge.is_some()
    }

    pub(super) fn size_press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.resize.released = false;
        if self.popups.is_open() || self.put.is_dragging() || self.resize.menu {
            return false;
        }
        let Some(shape) = self.drawn else { return false };
        let x = f32::from(event.position.x) - shape.left;
        let y = f32::from(event.position.y) - shape.top;
        if !(0.0..shape.width).contains(&x) || !(0.0..shape.height).contains(&y) {
            return false;
        }
        let bar = self.face == Face::Bar && !self.is_open();
        if event.button == MouseButton::Right && (bar || self.is_open() && y < 44.0) {
            if bar {
                self.unfold(OpenedBy::Click, window, cx);
            }
            self.resize.menu = true;
            cx.notify();
            return true;
        }
        if event.button != MouseButton::Left {
            return false;
        }
        let flipped = self.put.stage().is_anchored_below();
        let point = (f64::from(x), f64::from(y));
        let size = (f64::from(shape.width), f64::from(shape.height));
        let handle = if self.bar_handles(event.modifiers.alt || self.resize.alt) {
            bar_zone(point, size).edge
        } else if self.is_open() && self.face == Face::Panel {
            let zone = panel_zone(point, size, flipped);
            let free = if flipped { shape.height - y } else { y };
            match self.put.stage().side() {
                Some(Edge::Left) if x < 10.0 => None,
                Some(Edge::Right) if shape.width - x < 10.0 => None,
                _ if free < 22.0 && x < 26.0 => Some(Handle::LeftCorner),
                _ if free < 22.0 && shape.width - x < 26.0 => Some(Handle::RightCorner),
                _ if free < 10.0 => Some(Handle::Free),
                _ => zone.edge,
            }
        } else {
            None
        };
        let (Some(handle), Some(from)) = (handle, self.put.cursor()) else { return false };
        let scale = if bar { self.settings.collapsed_scale } else { self.settings.expanded_scale };
        let from = (f64::from(from.x), f64::from(from.y));
        let pull = Pull { handle, flipped, per_unit: self.put.scale() * scale, from };
        let start = PanelSize { width: size.0 / scale, height: size.1 / scale };
        let hold = bar && self.settings.bar_resize == BarResize::Hold;
        let after = now(cx) + if hold { DRAG_HOLD.as_secs_f64() * 1000.0 } else { 0.0 };
        self.resize.pull = Some(Drag { pull, bar, start, key: self.size_key(), after, change: None });
        self.session.stand_down();
        self.forget_click();
        self.close_peek(true);
        self.away.pressing = true;
        cx.notify();
        true
    }

    pub(crate) fn resize_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if event.pressed_button != Some(MouseButton::Left) {
            return self.end_resize(cx);
        }
        let Some(drag) = &self.resize.pull else { return false };
        let Some(at) = self.put.cursor().filter(|_| now(cx) >= drag.after) else { return true };
        let (mut dx, dy) = drag.pull.grown((f64::from(at.x), f64::from(at.y)));
        if dx == 0.0 && dy == 0.0 && drag.change.is_none() {
            return true;
        }
        if self.put.stage().side().is_some() {
            dx /= 2.0;
        }
        let start = drag.start;
        let change = if drag.bar {
            let work = self.put.stage().work_room.map_or(self.room.width, |area| area.0);
            let (least, most) = BAR_FIXED_RANGE;
            let cap = ((work - 56.0) / self.settings.collapsed_scale).floor().clamp(least, most);
            let width = (start.width + dx).round().clamp(least, cap);
            self.settings.bar_fixed_width = width;
            self.settings.bar_mode = WidthMode::Fixed;
            SizeChange::Bar(width)
        } else {
            let key = drag.key.clone();
            let (w, h) = self.limits();
            let usual = self.settings.panel;
            let width = (start.width + dx).round().clamp(w.least, w.most);
            let height = (start.height + dy).round().clamp(h.least, h.most);
            let presets = panel_presets((usual.width, usual.height), w, h);
            let size = if dx != 0.0 && dy != 0.0 && let Some(preset) = snap_preset(width, height, &presets) {
                PanelSize { width: preset.width, height: preset.height }
            } else {
                PanelSize {
                    width: if dx == 0.0 { width } else { snap(width, &width_detents(usual.width, w)).0 },
                    height: if dy == 0.0 { height } else { snap(height, &height_detents(usual.height, h)).0 },
                }
            };
            self.sized(&key, size)
        };
        if let Some(drag) = self.resize.pull.as_mut() {
            drag.change = Some(change);
        }
        self.sit(cx);
        true
    }

    pub(crate) fn end_resize(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.resize.pull.take() else { return false };
        self.away.pressing = false;
        self.resize.released = true;
        self.linger.reset();
        if let Some(change) = drag.change {
            self.host.resized(change, cx);
        }
        self.report_headers(cx);
        cx.notify();
        true
    }

    pub(super) fn grips(&self, theme: &Theme, shape: Outline) -> Vec<Div> {
        let panel = self.face == Face::Panel && self.is_open();
        let alt = self.resize.alt || self.resizing();
        if !panel && !self.bar_handles(alt) {
            return Vec::new();
        }
        let flipped = self.put.stage().is_anchored_below();
        let at = |handle| div().absolute().cursor(cursor(handle, flipped)).block_mouse_except_scroll();
        let edge = |made: Div| if flipped { made.top_0() } else { made.bottom_0() };
        let mut grips = Vec::new();
        for (left, handle) in [(true, Handle::Left), (false, Handle::Right)] {
            if self.put.stage().side() == Some(if left { Edge::Left } else { Edge::Right }) {
                continue;
            }
            let side = |made: Div| if left { made.left_0() } else { made.right_0() };
            let mut grip = side(at(handle)).w(px(10.0)).top_0().h_full();
            if !panel && alt {
                grip = grip.flex().items_center().justify_center().child(
                    div().w(px(2.0)).h(px(14.0)).rounded_full().bg(theme.colors.dim)
                );
            }
            grips.push(grip);
            if panel {
                let corner = if left { Handle::LeftCorner } else { Handle::RightCorner };
                grips.push(edge(side(at(corner))).w(px(26.0)).h(px(22.0)));
            }
        }
        if panel {
            grips.push(edge(at(Handle::Free)).left(px(26.0)).right(px(26.0)).h(px(10.0)).flex()
                .items_center().justify_center().child(
                    div().w(px(shape.width.min(48.0))).h(px(3.0)).rounded_full().bg(theme.colors.edge)
                ));
        }
        grips
    }

    pub(super) fn size_menu(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.resize.menu || !self.is_open() {
            return None;
        }
        let (w, h) = self.limits();
        let usual = self.settings.panel;
        let [small, normal, large] = panel_presets((usual.width, usual.height), w, h);
        let choices = [
            (Word::CompactSize, Some((small.width, small.height))),
            (Word::NormalSize, Some((normal.width, normal.height))),
            (Word::LargeSize, Some((large.width, large.height))),
            (Word::MaxSize, Some((w.most, h.most))),
            (Word::ResetPosition, None),
        ];
        let buttons = choices.into_iter().enumerate().map(|(index, (label, size))| {
            let island = cx.weak_entity();
            Button::new(("size", index), label.text(theme.lang)).size(Size::S).on_press(move |_, cx| {
                drop(island.update(cx, |island, cx| {
                    island.resize.menu = false;
                    if let Some((width, height)) = size {
                        let key = island.size_key();
                        let change = island.sized(&key, PanelSize { width, height });
                        island.host.resized(change, cx);
                        island.sit(cx);
                    } else {
                        island.send_home(cx);
                    }
                    cx.notify();
                }));
            })
        });
        let close = cx.weak_entity();
        let menu = div().absolute().top_0().left_0().size_full().occlude()
            .flex().items_center().justify_center()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                drop(close.update(cx, |island, cx| {
                    island.resize.menu = false;
                    cx.notify();
                }));
            })
            .child(div().occlude().p(unit(8.0)).bg(theme.colors.popup).rounded(theme.radius(Radius::Medium))
                .flex().flex_col().items_center().gap(unit(4.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(Word::AdjustSize.shared(theme.lang))
                .child(div().flex().flex_wrap().gap(unit(4.0)).children(buttons)));
        Some(menu.into_any_element())
    }
}
