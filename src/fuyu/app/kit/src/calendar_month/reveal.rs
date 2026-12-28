use std::{cell::Cell, rc::Rc};

use gpui::{AnyElement, App, Bounds, ContentMask, Element, ElementId, Entity, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Window, point, px};

use super::{Day, Hand, Shown};

#[derive(Default)]
pub(super) struct View {
    offset: Pixels,
    visible: Option<(Day, Rc<Cell<bool>>)>,
    followed: Option<Day>,
}

impl Hand {
    pub(super) fn confirm(&self, day: Day, window: &mut Window, cx: &mut App) {
        if !self.open(day) {
            return;
        }
        let ready = {
            let shown = self.state.read(cx);
            if !shown.month.has(day) {
                return;
            }
            shown.view.visible.as_ref().is_some_and(|(seen, ready)| *seen == day && ready.get())
        };
        if ready {
            self.pick(day, window, cx);
        } else {
            self.state.update(cx, |shown, cx| {
                shown.view.followed = None;
                cx.notify();
            });
        }
    }
}

#[derive(Default)]
struct Shared {
    rows: Cell<Option<LayoutId>>,
    cell: Cell<Option<LayoutId>>,
    offset: Cell<Pixels>,
    moved: Cell<bool>,
    ready: Cell<Option<Rc<Cell<bool>>>>,
}

#[derive(Clone, Default)]
pub(super) struct Target(Rc<Shared>);

impl Target {
    pub(super) fn measure(&self, child: AnyElement) -> AnyElement {
        Measured { child, cell: Rc::clone(&self.0) }.into_any_element()
    }

    pub(super) fn rows(&self, child: AnyElement) -> AnyElement {
        Rows { child, shared: Rc::clone(&self.0) }.into_any_element()
    }

    pub(super) fn frame(self, child: AnyElement, state: Entity<Shown>, day: Day, weeks: bool) -> impl IntoElement {
        Frame { child, shared: self.0, layout: None, state, day, weeks }
    }
}

struct Measured {
    child: AnyElement,
    cell: Rc<Shared>,
}

impl Element for Measured {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let id = self.child.request_layout(window, cx);
        self.cell.cell.set(Some(id));
        (id, ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.prepaint(window, cx);
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.paint(window, cx);
    }
}

struct Rows {
    child: AnyElement,
    shared: Rc<Shared>,
}

impl Element for Rows {
    type RequestLayoutState = ();
    type PrepaintState = Option<ContentMask<Pixels>>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let id = self.child.request_layout(window, cx);
        self.shared.rows.set(Some(id));
        (id, ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) -> Self::PrepaintState {
        let offset = self.shared.offset.get();
        let mask = (offset != px(0.0)).then_some(ContentMask { bounds });
        window.with_content_mask(mask, |window| {
            window.with_element_offset(point(px(0.0), offset), |window| {
                self.child.prepaint(window, cx);
            });
        });
        mask
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), mask: &mut Self::PrepaintState, window: &mut Window, cx: &mut App) {
        window.with_content_mask(*mask, |window| self.child.paint(window, cx));
        if let Some(ready) = self.shared.ready.take() {
            if self.shared.moved.get() {
                cx.spawn(async move |_| ready.set(true)).detach();
            } else {
                ready.set(true);
            }
        }
    }
}

fn snap_up(value: Pixels, scale: f32) -> Pixels {
    px((f32::from(value) * scale).ceil() / scale)
}

fn snap_down(value: Pixels, scale: f32) -> Pixels {
    px((f32::from(value) * scale).floor() / scale)
}

fn shift(rows: Bounds<Pixels>, room: Bounds<Pixels>, cell: Bounds<Pixels>, previous: Pixels, follow: bool, scale: f32) -> Pixels {
    let eps = px(0.5 / scale);
    if room.is_empty() || cell.is_empty() || room.size.height + eps < cell.size.height {
        return px(0.0);
    }
    let lowest = snap_down(room.bottom() - rows.bottom(), scale).min(px(0.0));
    let offset = previous.clamp(lowest, px(0.0));
    if !follow {
        return offset;
    }
    let low = snap_up(room.top() - cell.top(), scale);
    let high = snap_down(room.bottom() - cell.bottom(), scale);
    let wanted = if low <= high {
        offset.max(low).min(high)
    } else {
        px(((f32::from(room.top() - cell.top() + room.bottom() - cell.bottom()) * 0.5) * scale).round() / scale)
    };
    wanted.clamp(lowest, px(0.0))
}

struct Frame {
    child: AnyElement,
    shared: Rc<Shared>,
    layout: Option<LayoutId>,
    state: Entity<Shown>,
    day: Day,
    weeks: bool,
}

impl Frame {
    fn locate(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        self.shared.offset.set(px(0.0));
        self.shared.moved.set(false);
        self.shared.ready.set(None);
        let (Some(frame_id), Some(rows_id)) = (self.layout, self.shared.rows.get()) else {
            self.state.update(cx, |shown, _| shown.view = View::default());
            return None;
        };
        let delta = bounds.origin - window.layout_bounds(frame_id).origin;
        let raw_rows = window.layout_bounds(rows_id);
        let rows = Bounds::new(raw_rows.origin + delta, raw_rows.size);
        let cell_id = self.shared.cell.get();
        let scale = window.scale_factor().max(0.01);
        let eps = px(0.5 / scale);
        self.state.update(cx, |shown, _| {
            let view = &mut shown.view;
            let Some(id) = cell_id else {
                *view = View::default();
                return None;
            };
            let room = rows.intersect(&window.content_mask().bounds);
            let raw_cell = window.layout_bounds(id);
            let cell = Bounds::new(raw_cell.origin + delta, raw_cell.size);
            let keyboard = window.last_input_was_keyboard();
            let follow = keyboard && view.followed != Some(self.day);
            view.followed = keyboard.then_some(self.day);
            let previous = window.pixel_snap(view.offset);
            let offset = shift(rows, room, cell, previous, follow, scale);
            let moved = (previous - offset).abs() > eps;
            view.offset = offset;
            self.shared.offset.set(offset);
            self.shared.moved.set(moved);
            let at = Bounds::new(point(cell.left(), cell.top() + offset), cell.size);
            let left = if self.weeks { rows.left() } else { at.left() };
            let shown_bounds = Bounds::from_corners(point(left, at.top()), point(at.right(), at.bottom()));
            let fits = !room.is_empty()
                && !at.is_empty()
                && shown_bounds.left() >= room.left() - eps
                && shown_bounds.right() <= room.right() + eps
                && shown_bounds.top() >= room.top() - eps
                && shown_bounds.bottom() <= room.bottom() + eps;
            if !fits {
                view.visible = None;
                follow.then_some(shown_bounds)
            } else {
                let ready = Rc::new(Cell::new(false));
                view.visible = Some((self.day, Rc::clone(&ready)));
                self.shared.ready.set(Some(ready));
                None
            }
        })
    }
}

impl Element for Frame {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        self.shared.rows.set(None);
        self.shared.cell.set(None);
        self.shared.ready.set(None);
        self.state.update(cx, |shown, _| {
            shown.view.visible = None;
        });
        let id = self.child.request_layout(window, cx);
        self.layout = Some(id);
        (id, ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        let autoscroll = self.locate(bounds, window, cx);
        self.child.prepaint(window, cx);
        if let Some(autoscroll) = autoscroll {
            window.request_autoscroll(autoscroll);
        }
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.paint(window, cx);
    }
}
