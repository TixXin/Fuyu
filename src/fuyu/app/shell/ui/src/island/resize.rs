mod bar;
mod menu;

use app_kit::{DragOut, Theme, Tween, corner::turn};
use app_shell_core::{
    open::linger::Bounds as Margins,
    bar::room::WidthMode,
    pages::size::{MAX_HEIGHT, MAX_WIDTH, MIN_HEIGHT, MIN_WIDTH, PageSizes, PanelSize},
    place::{
        DRAG_HOLD, Edge, Position, lifted_position,
        resize::{
            EDGE_DWELL, Grips, Handle, Limits, Pointer, Pull, height_detents, panel_presets,
            panel_zone, snap, snap_preset, width_detents,
        },
    },
    settings::{BarResize, MIN_PANEL_HEIGHT, PowerMode},
};
use app_shell_native::Outline;
use gpui::{
    AnyElement, Bounds, Context, CursorStyle, Hsla, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, PathBuilder, Pixels, Styled, Task, Window, canvas, div, fill,
    point, px, size,
};

use super::{Face, Island, guides::{Note, Pulled}, now};
use crate::{SizeChange, drag::Layout};

const LIFT_GAP: f64 = 10.0;
const MARK_INSET: f32 = 5.0;
const MARK_TAIL: f32 = 4.0;
const SIDE_MARK: f32 = 64.0;

#[derive(Default)]
pub(super) struct Resize {
    pull: Option<Drag>,
    controls: Vec<Bounds<Pixels>>,
    guarded_control: Option<Bounds<Pixels>>,
    control_origin: Option<(i32, i32, f64)>,
    at: Option<(f64, f64)>,
    hover: Hover,
    wait: Option<Task<()>>,
    fade: Option<Tween>,
    mark: Option<(Handle, Tween)>,
    pub(super) note: Option<Note>,
    bar_noted: Option<(WidthMode, f64)>,
    natural: Option<f64>,
    rim: Option<Outline>,
    alt: bool,
    pub menu: bool,
    owner: Option<menu::Menu>,
    bar_round: u64,
    bar_menu: Option<bar::Menu>,
    pub released: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Hover {
    near: bool,
    handle: Option<Handle>,
}

struct Lift {
    bottom: i32,
    least_top: i32,
    on_floor: bool,
    from: Position,
    before: Option<Position>,
}

struct Drag {
    held: Handle,
    fits: bool,
    bar: bar::Original,
    lift: Option<Lift>,
    pull: Pull,
    grips: Grips,
    start: PanelSize,
    key: String,
    original: Option<PanelSize>,
    usual: PanelSize,
    reset: Option<PanelSize>,
    moved: bool,
    after: f64,
    change: Option<SizeChange>,
}

impl Drag {
    fn pulled(&self) -> Option<Pulled<'_>> {
        let Grips::Panel { wall, .. } = self.grips else { return None };
        let handle = self.pull.handle;
        Some(Pulled {
            key: &self.key,
            usual: self.usual,
            wide: handle != Handle::Free,
            tall: !matches!(handle, Handle::Left | Handle::Right),
            corner: handle.is_corner(),
            from_above: self.pull.flipped,
            wall,
        })
    }
}

impl Resize {
    fn clear_hover(&mut self) {
        self.at = None;
        self.guarded_control = None;
        self.hover = Hover::default();
        self.wait = None;
        self.fade = None;
        self.mark = None;
    }

    fn ready(&self, hover: Hover) -> Option<Handle> {
        hover.handle.filter(|handle| {
            !handle.waits() || (self.hover.handle == Some(*handle) && self.wait.is_none())
        })
    }

    pub fn blocks_hover(&self) -> bool {
        self.pull.is_some() || self.menu
    }
}

fn cursor(handle: Handle, flipped: bool) -> CursorStyle {
    match handle.pointer(flipped) {
        Pointer::Sideways => CursorStyle::ResizeLeftRight,
        Pointer::Upright => CursorStyle::ResizeUpDown,
        Pointer::Move => CursorStyle::OpenHand,
        Pointer::Falling => CursorStyle::ResizeUpLeftDownRight,
        Pointer::Rising => CursorStyle::ResizeUpRightDownLeft,
    }
}

fn paint_corner(handle: Handle, above: bool, shape: Outline, color: Hsla, window: &mut Window) {
    let radius = match (above, handle.is_left()) {
        (true, true) => shape.radii[0],
        (true, false) => shape.radii[1],
        (false, false) => shape.radii[2],
        (false, true) => shape.radii[3],
    };
    let round = (radius - MARK_INSET).max(0.0);
    let (left, top) = (shape.left + MARK_INSET, shape.top + MARK_INSET);
    let (right, bottom) = (shape.left + shape.width - MARK_INSET, shape.top + shape.height - MARK_INSET);
    let (x, inward) = if handle.is_left() { (left, 1.0) } else { (right, -1.0) };
    let (y, down) = if above { (top, 1.0) } else { (bottom, -1.0) };
    let mut path = PathBuilder::stroke(px(2.0));
    path.move_to(point(px(x), px(y + down * (round + MARK_TAIL))));
    path.line_to(point(px(x), px(y + down * round)));
    turn(&mut path, point(px(x), px(y + down * round)), point(px(x), px(y)), point(px(x + inward * round), px(y)), shape.exponent);
    path.line_to(point(px(x + inward * (round + MARK_TAIL)), px(y)));
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

impl Island {
    pub(crate) fn resizing(&self) -> bool {
        self.resize.pull.is_some()
    }

    pub(crate) fn reset_grip(&mut self) {
        self.resize = Resize { bar_round: self.resize.bar_round, ..Resize::default() };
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

    pub(super) fn pulled(&self) -> Option<Pulled<'_>> {
        self.resize.pull.as_ref().filter(|drag| drag.moved)?.pulled()
    }

    pub(super) fn limits(&self, key: &str) -> (Limits, Limits) {
        let (w, h) = self.put.stage().work_room.unwrap_or((self.room.width, self.room.height));
        let scale = self.settings.expanded_scale;
        let low = if key.is_empty() { MIN_PANEL_HEIGHT } else { MIN_HEIGHT };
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

    fn grips_blocked(&self) -> bool {
        self.picture.is_some()
            || self.is_hidden()
            || self.resize.menu
            || self.put.is_dragging()
            || self.popups.is_open()
            || self.shown.asking.is_some()
            || self.files.is_over()
            || self.files.stands_aside()
            || self.away.carrying
    }

    fn resize_grips(&self, alt: bool) -> Option<Grips> {
        if self.grips_blocked() {
            return None;
        }
        if let Some(drag) = &self.resize.pull {
            return Some(drag.grips);
        }
        let stage = self.put.stage();
        if self.face == Face::Panel && self.is_open() {
            return Some(Grips::Panel {
                flipped: stage.is_anchored_below(),
                wall: stage.side(),
                both: stage.attached_edge != Some(Edge::Top) && !stage.is_anchored_below() && self.lines.notch().is_none(),
            });
        }
        if self.face != Face::Bar || self.is_open()
            || stage.side().is_some() || self.lines.notch().is_some()
        {
            return None;
        }
        let enabled = match self.settings.bar_resize {
            BarResize::Off => false,
            BarResize::Alt => alt,
            BarResize::Hover | BarResize::Hold => true,
        };
        enabled.then_some(Grips::Bar)
    }

    pub(super) fn margins(&self) -> Margins {
        self.resize_grips(false).map(Grips::reach).unwrap_or_default()
    }

    pub(super) fn around(&self, drawn: Outline) -> Option<Outline> {
        if let Some(around) = self.bar_around() {
            return Some(around);
        }
        if self.resizing() && self.face == Face::Panel {
            let (window, scale) = (self.put.window(), self.put.scale() as f32);
            return Some(Outline {
                width: window.width as f32 / scale,
                height: window.height as f32 / scale,
                ..Outline::default()
            });
        }
        let reach = self.margins();
        let grown = |radius: f32, by: f64| if radius > 0.0 { radius + by as f32 } else { radius };
        (reach != Margins::default()).then(|| Outline {
            left: drawn.left - reach.left as f32,
            top: drawn.top - reach.top as f32,
            width: drawn.width + (reach.left + reach.right) as f32,
            height: drawn.height + (reach.top + reach.bottom) as f32,
            radii: std::array::from_fn(|at| grown(drawn.radii[at], if at < 2 { reach.top } else { reach.bottom })),
            flush: drawn.flush,
            shoulder: 0.0,
            exponent: drawn.exponent,
        })
    }

    pub(crate) fn reaches(&self, (x, y): (f32, f32)) -> bool {
        let reach = self.margins();
        self.drawn.is_some_and(|shape| {
            let (left, top) = (shape.left - reach.left as f32, shape.top - reach.top as f32);
            let (right, bottom) = (shape.left + shape.width + reach.right as f32, shape.top + shape.height + reach.bottom as f32);
            (left..right).contains(&x) && (top..bottom).contains(&y)
        })
    }

    pub(super) fn over_bar_grip(&self) -> bool {
        if self.resize_grips(self.resize.alt) != Some(Grips::Bar) {
            return false;
        }
        let (Some(shape), Some((x, y))) = (self.drawn, self.spot) else { return false };
        let point = (x - f64::from(shape.left), y - f64::from(shape.top));
        let size = (f64::from(shape.width), f64::from(shape.height));
        Grips::Bar.hit(point, size).is_some()
    }

    pub(crate) fn panel_controls(&mut self, areas: &[Bounds<Pixels>]) {
        self.resize.controls.extend_from_slice(areas);
    }

    fn panel_hover(&self, grips: Grips, (x, y): (f64, f64), shape: Outline) -> Hover {
        let at = (x - f64::from(shape.left), y - f64::from(shape.top));
        let size = (f64::from(shape.width), f64::from(shape.height));
        let Some(at) = grips.pulled_in(at, size) else { return Hover::default() };
        let zone = panel_zone(at, size, grips.flipped());
        let position = point(px(x as f32), px(y as f32));
        let handle = grips.hit(at, size).filter(|handle| {
            if (handle.is_corner() || matches!(handle, Handle::Left | Handle::Right))
                && self.resize.guarded_control.is_some_and(|area| area.contains(&position))
            {
                return false;
            }
            (!handle.waits() || *handle == Handle::Top || zone.edge == Some(*handle))
                && !self.resize.controls.iter().any(|area| area.contains(&position))
        });
        Hover { near: zone.near.contains(&Handle::Grab), handle }
    }

    fn refresh_grip(&mut self, cx: &mut Context<Self>) {
        let hover = match (self.resize_grips(false), self.drawn, self.resize.at) {
            (Some(grips @ Grips::Panel { .. }), Some(shape), Some(at))
                if !self.away.pressing && !cx.has_active_drag() && !DragOut::is_on(cx) =>
            {
                if self.morph.as_ref().is_none_or(|morph| morph.done(now(cx))) {
                    self.panel_hover(grips, at, shape)
                } else {
                    Hover::default()
                }
            }
            (_, Some(_), Some(at)) if !self.away.pressing && !cx.has_active_drag() && !DragOut::is_on(cx) => self.bar_hover(at),
            _ => Hover::default(),
        };
        self.set_grip_hover(hover, cx);
    }

    fn set_grip_hover(&mut self, hover: Hover, cx: &mut Context<Self>) {
        if self.resize.hover == hover {
            return;
        }
        if self.resize.hover.handle != hover.handle {
            self.resize.wait = hover.handle.filter(|handle| handle.waits()).map(|edge| {
                cx.spawn(async move |island, cx| {
                    cx.background_executor().timer(EDGE_DWELL).await;
                    drop(island.update(cx, |island, cx| {
                        if island.resize.hover.handle == Some(edge) {
                            island.resize.wait = None;
                            cx.notify();
                        }
                    }));
                })
            });
        }
        self.resize.hover = hover;
        cx.notify();
    }

    pub(super) fn track_grip(&mut self, spot: Option<(f64, f64)>, cx: &mut Context<Self>) {
        if !matches!(self.face, Face::Panel | Face::Bar) || self.resizing() || self.resize.at == spot {
            return;
        }
        self.resize.at = spot;
        if let Some(area) = self.resize.guarded_control
            && !spot.is_some_and(|(x, y)| area.contains(&point(px(x as f32), px(y as f32))))
        {
            self.resize.guarded_control = None;
        }
        self.refresh_grip(cx);
    }

    fn stored_size(&self, key: &str) -> Option<PanelSize> {
        if key.is_empty() {
            Some(self.settings.panel)
        } else {
            self.settings.page_sizes.get(key).copied()
        }
    }

    fn default_size(&self, key: &str) -> PanelSize {
        let sizes = PageSizes {
            panel: self.settings.panel,
            own: &Default::default(),
            shared_with: self.settings.same_size_everywhere.then_some(key),
        };
        let declared = self.active_entry().and_then(|page| page.height);
        sizes.of(self.active.as_deref().unwrap_or_default(), declared)
    }

    pub(super) fn size_press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.resize.menu && self.resize.owner.as_ref().is_none_or(|menu| !menu.visible_in(window)) {
            return true;
        }
        self.resize.released = false;
        if self.grips_blocked() || cx.has_active_drag() || DragOut::is_on(cx) {
            return false;
        }
        if self.resizing() {
            return true;
        }
        let Some(shape) = self.drawn else { return false };
        let x = f32::from(event.position.x) - shape.left;
        let y = f32::from(event.position.y) - shape.top;
        let inside = (0.0..shape.width).contains(&x) && (0.0..shape.height).contains(&y);
        let bar = self.face == Face::Bar && !self.is_open();
        let end = self.bar_end(Self::spot_of_press(event.position), event.modifiers.alt || self.resize.alt).filter(|_| bar);
        let around = event.button == MouseButton::Left
            && (end.is_some() || self.reaches((f32::from(event.position.x), f32::from(event.position.y))));
        if !inside && !around {
            return false;
        }
        if event.button == MouseButton::Right && bar {
            self.open_bar_menu(window, cx);
            return true;
        }
        if event.button == MouseButton::Right && self.is_open() && y < 44.0 {
            self.open_size_menu(window, cx);
            return true;
        }
        if event.button != MouseButton::Left {
            return false;
        }
        let size = (f64::from(shape.width), f64::from(shape.height));
        let grips = if end.is_some() { Some(Grips::Bar) } else { self.resize_grips(event.modifiers.alt || self.resize.alt) };
        let Some(grips) = grips else { return false };
        let at = (f64::from(f32::from(event.position.x)), f64::from(f32::from(event.position.y)));
        let handle = match grips {
            Grips::Bar => end.filter(|(handle, waits)| !waits || self.resize.ready(self.resize.hover) == Some(*handle)).map(|(handle, _)| handle),
            Grips::Panel { .. } => self.resize.ready(self.panel_hover(grips, at, shape)),
        };
        let Some(handle) = handle else {
            self.set_grip_hover(Hover::default(), cx);
            return false;
        };
        let Some(from) = self.put.cursor() else { return false };
        let scale = if bar { self.settings.collapsed_scale } else { self.settings.expanded_scale };
        let from = (f64::from(from.x), f64::from(from.y));
        let flipped = grips.flipped() || handle.lifts();
        let pull = Pull { handle: handle.across_from(), flipped, per_unit: self.put.scale() * scale, from };
        let key = self.size_key();
        let start = if bar {
            PanelSize { width: size.0 / scale, height: size.1 / scale }
        } else {
            let panel = self.panel_size();
            self.fitted(&key, PanelSize { width: panel.width / scale, height: panel.height / scale })
        };
        if bar {
            self.resize.natural = (self.settings.bar_mode == WidthMode::Auto).then_some(start.width);
        }
        let hold = bar && self.settings.bar_resize == BarResize::Hold;
        let pressed = now(cx);
        let after = pressed + if hold { DRAG_HOLD.as_secs_f64() * 1000.0 } else { 0.0 };
        let reset = (handle == Handle::Grab && event.click_count == 2).then(|| self.default_size(&key));
        self.resize.at = Some(at);
        self.resize.guarded_control = None;
        let lift = self.put.layout().filter(|_| handle.lifts()).and_then(|layout| self.lift(shape, &layout));
        let bar_original = bar::Original::of(&self.settings);
        self.resize.pull = Some(Drag {
            held: handle, fits: bar && event.click_count == 2, bar: bar_original, lift, pull, grips, start, original: self.stored_size(&key), key, usual: self.settings.panel,
            reset, moved: false, after, change: None,
        });
        self.interrupt_page_gestures(pressed);
        self.session.stand_down();
        self.forget_click();
        self.close_peek(true);
        self.away.pressing = true;
        cx.notify();
        true
    }

    fn fitted(&self, key: &str, size: PanelSize) -> PanelSize {
        let (w, h) = self.limits(key);
        PanelSize {
            width: size.width.round().clamp(w.least, w.most),
            height: size.height.round().clamp(h.least, h.most),
        }
    }

    fn panel_drag(&self, drag: &Drag, dx: f64, dy: f64) -> PanelSize {
        let (w, h) = self.limits(&drag.key);
        let (start, usual) = (drag.start, drag.usual);
        let width = (start.width + dx).clamp(w.least, w.most);
        let height = (start.height + dy).clamp(h.least, h.most);
        if drag.pull.handle != Handle::Grab && dx != 0.0 && dy != 0.0 {
            let presets = panel_presets((usual.width, usual.height), w, h);
            if let Some(preset) = snap_preset(width, height, &presets) {
                return PanelSize { width: preset.width, height: preset.height };
            }
        }
        PanelSize {
            width: if dx == 0.0 { start.width } else { snap(width, &width_detents(usual.width, w)).0 },
            height: if dy == 0.0 { start.height } else { snap(height, &height_detents(usual.height, h)).0 },
        }
    }

    fn preview_size(&mut self, drag: &mut Drag, size: PanelSize) -> bool {
        let stored = self.stored_size(&drag.key);
        let preview = match &drag.change {
            Some(SizeChange::Page(_, size) | SizeChange::Panel(size)) => Some(*size),
            _ => None,
        };
        if stored != preview.or(drag.original) {
            drag.original = stored;
        }
        if self.fitted(&drag.key, size) == drag.start {
            drag.change = None;
            if stored == drag.original {
                return false;
            }
            if let Some(original) = drag.original {
                self.sized(&drag.key, original);
            } else {
                self.settings.page_sizes.remove(&drag.key);
            }
        } else {
            if preview == Some(size) && stored == preview {
                return false;
            }
            drag.change = Some(self.sized(&drag.key, size));
        }
        true
    }

    fn pull_to_cursor(&mut self, drag: &mut Drag) -> bool {
        let Some(at) = self.put.cursor() else { return false };
        let wall = matches!(drag.grips, Grips::Panel { wall: Some(_), .. });
        let (dx, dy) = drag.pull.grown_from((f64::from(at.x), f64::from(at.y)), wall);
        if dx == 0.0 && dy == 0.0 && drag.change.is_none() {
            return false;
        }
        if drag.grips == Grips::Bar {
            return self.pull_bar(drag, dx);
        }
        let mut size = self.panel_drag(drag, dx, dy);
        if let Some(lift) = &drag.lift {
            let room = f64::from(lift.bottom - lift.least_top) / drag.pull.per_unit;
            size.height = size.height.min(room.floor().max(drag.start.height));
        }
        if size != drag.start {
            drag.moved = true;
            drag.reset = None;
        }
        let resized = self.preview_size(drag, size);
        let height = (size.height * drag.pull.per_unit).round() as i32;
        drag.lift.as_ref().is_some_and(|lift| self.lift_to(lift, height, size.height == drag.start.height)) || resized
    }

    fn lift(&self, shape: Outline, layout: &Layout) -> Option<Lift> {
        let (stage, window, scale) = (self.put.stage(), self.put.window(), self.put.scale());
        if stage.side().is_some() {
            return None;
        }
        let px = |at: f64| window.top + (at * scale).round() as i32;
        let top = px(f64::from(shape.top));
        let highest = px(stage.align.work_top) + (LIFT_GAP * scale).round() as i32;
        let bottom = px(f64::from(shape.top + shape.height));
        let before = self.position();
        Some(Lift {
            bottom,
            least_top: highest.min(top),
            on_floor: bottom >= px(stage.align.work_top + stage.align.work_height),
            from: before.unwrap_or_else(|| lifted_position(stage, &layout.known, window, scale, top)),
            before,
        })
    }

    fn lift_to(&mut self, lift: &Lift, height: i32, same: bool) -> bool {
        let top = lift.bottom - height;
        let sinks = lift.on_floor && lift.before.is_some_and(|before| before.y >= top);
        let position = if same || sinks { lift.before } else { Some(Position { y: top, ..lift.from }) };
        self.put.try_position(position)
    }

    pub(crate) fn resize_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let at = (f64::from(f32::from(event.position.x)), f64::from(f32::from(event.position.y)));
        if event.pressed_button != Some(MouseButton::Left) {
            if event.pressed_button.is_none() {
                self.track_grip(Some(at), cx);
            }
            return self.end_resize(cx);
        }
        if !self.resizing() || self.grips_blocked() || cx.has_active_drag() || DragOut::is_on(cx) {
            return false;
        }
        let Some(mut drag) = self.resize.pull.take() else { return false };
        self.resize.at = Some(at);
        let changed = now(cx) >= drag.after && self.pull_to_cursor(&mut drag);
        let lifts = drag.lift.is_some();
        if drag.moved && drag.grips == Grips::Bar {
            self.note_bar(false, cx);
        } else if drag.moved {
            self.resize.bar_noted = None;
            self.note_size(drag.pulled(), false, cx);
        }
        self.resize.pull = Some(drag);
        if changed {
            self.settle(lifts, cx);
            cx.notify();
        }
        true
    }

    pub(crate) fn end_resize(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(mut drag) = self.resize.pull.take() else { return false };
        self.away.pressing = false;
        self.resize.released = true;
        self.linger.reset();
        if drag.grips != Grips::Bar {
            let changed = if let Some(size) = drag.reset {
                self.preview_size(&mut drag, size)
            } else {
                drag.moved && self.pull_to_cursor(&mut drag)
            };
            if changed {
                self.end_at_rest();
                self.settle(drag.lift.is_some(), cx);
            }
            if drag.moved || changed {
                self.resize.bar_noted = None;
                self.note_size(drag.pulled(), true, cx);
            }
        }
        if drag.grips == Grips::Bar && (drag.moved || drag.fits) {
            if !drag.moved {
                self.fit_bar(&mut drag);
                self.sit(cx);
            }
            self.note_bar(true, cx);
        }
        if let Some(lift) = drag.lift {
            let position = self.position();
            self.put.try_position(lift.before);
            self.keep_position(position, cx);
        }
        if let Some(change) = drag.change {
            self.host.resized(change, cx);
        }
        self.report_headers(cx);
        cx.notify();
        true
    }

    pub(super) fn stands_still(&self, cx: &Context<Self>) -> bool {
        self.settings.motion.reduced || cx.reduce_motion() || self.power() == PowerMode::Saver
    }

    fn side_mark(&self, x: f32, at: f32, room: f32, middle: f32) -> Bounds<Pixels> {
        let long = SIDE_MARK.min(room.max(0.0));
        let reach = (room - long).max(0.0) / 2.0;
        let mark = |y: f32| Bounds::centered_at(point(px(x), px(y)), size(px(2.0), px(long)));
        let y = at.clamp(middle - reach, middle + reach);
        let Some(control) = self.resize.controls.iter().find(|control| mark(y).intersects(control)) else { return mark(y) };
        let (above, below) = (f32::from(control.top()) - long / 2.0, f32::from(control.bottom()) + long / 2.0);
        mark(if y < f32::from(control.center().y) { above } else { below })
    }

    fn paint_grips(&mut self, shape: Outline, window: &mut Window, cx: &mut Context<Self>) {
        let Some(grips @ Grips::Panel { .. }) = self.resize_grips(false) else {
            self.resize.clear_hover();
            return;
        };
        let held = self.resize.pull.as_ref().map(|drag| drag.held);
        if held.is_none() {
            self.refresh_grip(cx);
        }
        let hover = self.resize.hover;
        let active = held.or_else(|| self.resize.ready(hover));
        if let Some(handle) = active {
            let style = if held == Some(Handle::Grab) {
                CursorStyle::ClosedHand
            } else {
                cursor(handle, grips.flipped())
            };
            window.set_window_cursor_style(style);
        }
        let near = held.map_or(hover.near, |handle| handle == Handle::Grab);
        let target = if near { 1.0 } else { 0.0 };
        let still = self.stands_still(cx);
        let fade = self.resize.fade.get_or_insert_with(|| Tween::new(0.0));
        if still {
            *fade = Tween::new(target);
        } else {
            fade.aim(target, cx);
        }
        let opacity = fade.now(window, cx);
        let marked = active.filter(|handle| *handle != Handle::Grab);
        if self.resize.mark.as_ref().map(|(handle, _)| *handle) != marked {
            self.resize.mark = marked.map(|handle| {
                let mut shown = Tween::new(if still { 1.0 } else { 0.0 });
                shown.aim(1.0, cx);
                (handle, shown)
            });
        }
        if opacity == 0.0 && active.is_none() {
            return;
        }
        let theme = Self::theme(cx);
        let on_guide = self.is_on_guide(theme.lang);
        let colors = theme.colors;
        let accent = colors.accent.opacity(self.resize.mark.as_ref().map_or(1.0, |(_, shown)| shown.now(window, cx)));
        let dimensions = (f64::from(shape.width), f64::from(shape.height));
        for (handle, area) in grips.regions(dimensions) {
            let (x, y) = area.center();
            let center = point(px(shape.left + x as f32), px(shape.top + y as f32));
            if handle == Handle::Grab && opacity > 0.0 {
                let hot = active == Some(handle);
                let color = if hot { colors.accent } else { colors.dim };
                let width = (area.width as f32).min(if hot { 48.0 } else { 40.0 });
                let mark = Bounds::centered_at(center, size(px(width), px(4.0)));
                window.paint_quad(fill(mark, color.opacity(opacity)).corner_radii(px(2.0)));
            } else if on_guide {
                continue;
            } else if active == Some(handle) && handle.is_corner() {
                paint_corner(handle, handle.lifts() || grips.flipped(), shape, accent, window);
            } else if active == Some(handle) && handle.waits() {
                let mark = if matches!(handle, Handle::Left | Handle::Right) {
                    let at = self.resize.at.map_or(f32::from(center.y), |(_, y)| y as f32);
                    self.side_mark(f32::from(center.x), at, area.height as f32 - 40.0, f32::from(center.y))
                } else {
                    Bounds::centered_at(center, size(px(area.width as f32), px(2.0)))
                };
                window.paint_quad(fill(mark, accent).corner_radii(px(1.0)));
            }
        }
    }

    pub(super) fn grips(&mut self, theme: &Theme, shape: Outline, cx: &Context<Self>) -> Vec<AnyElement> {
        let window = self.put.window();
        let origin = (window.left, window.top, self.put.scale());
        if self.resize.control_origin.replace(origin) != Some(origin) || self.face != Face::Panel {
            self.resize.guarded_control = None;
        } else if let Some((x, y)) = self.resize.at && !self.resizing() && self.resize.guarded_control.is_none() {
            let at = point(px(x as f32), px(y as f32));
            self.resize.guarded_control = self.resize.controls.iter().find(|area| area.contains(&at)).copied();
        }
        self.resize.controls.clear();
        let alt = self.resize.alt && !self.resizing();
        let grips = self.resize_grips(alt);
        if matches!(grips, Some(Grips::Panel { .. })) {
            let island = cx.weak_entity();
            let marks = canvas(|_, _, _| (), move |_, (), window, cx| {
                drop(island.update(cx, |island, cx| island.paint_grips(shape, window, cx)));
            });
            return vec![marks.absolute().size_full().into_any_element()];
        }
        if !self.bar_pulls() {
            self.resize.clear_hover();
        }
        let Some(grips) = grips else { return Vec::new() };
        let size = (f64::from(shape.width), f64::from(shape.height));
        grips.regions(size).map(|(handle, area)| {
            let grip = div().absolute()
                .left(px(area.left as f32)).top(px(area.top as f32))
                .w(px(area.width as f32)).h(px(area.height as f32))
                .cursor(cursor(handle, grips.flipped()));
            if !alt {
                return grip.into_any_element();
            }
            let mark = div().w(px(2.0)).h(px(14.0)).rounded_full().bg(theme.colors.dim);
            grip.flex().items_center().justify_center().child(mark).into_any_element()
        }).collect()
    }
}
