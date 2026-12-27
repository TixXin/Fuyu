use std::{cell::Cell, rc::Rc};

use gpui::{Bounds, Context, DragMoveEvent, IntoElement, MouseButton, MouseExitEvent, Pixels, Point, Size, Styled, Window, canvas, px};

use crate::list::{carry::{Carried, EDGE, PACE}, rows::{Gap, home}};

use super::{Cursor, GroupOrder, OrderEvent, OrderSpec, Piece, Placement};

#[derive(Clone)]
pub(super) struct Moving(pub Carried);

pub(super) struct Drag {
    pub origin: Placement,
    pub target: Option<Placement>,
    pub gap: Option<Gap>,
    pub from: usize,
    pub size: Size<Pixels>,
    grip: Point<Pixels>,
    looked: Option<(Point<Pixels>, Point<Pixels>)>,
}

#[derive(Default)]
pub(super) struct Layout {
    visible: Cell<Bounds<Pixels>>,
    pub lanes: Vec<Cell<Bounds<Pixels>>>,
    pub rows: Vec<Cell<Bounds<Pixels>>>,
    pub empties: Vec<Cell<Bounds<Pixels>>>,
}

impl Layout {
    pub fn new(spec: &OrderSpec) -> Self {
        Self {
            visible: Cell::default(),
            lanes: spec.groups.iter().map(|_| Cell::default()).collect(),
            rows: (0..spec.total).map(|_| Cell::default()).collect(),
            empties: spec.groups.iter().map(|_| Cell::default()).collect(),
        }
    }

    fn gap(&self, spec: &OrderSpec, point: Point<Pixels>, across: bool, last: Option<Gap>) -> Option<Gap> {
        if !self.visible.get().contains(&point) || self.lanes.len() != spec.groups.len() || self.rows.len() != spec.total {
            return None;
        }
        let mut group = 0;
        for pair in self.lanes.windows(2) {
            let (a, b) = (pair[0].get(), pair[1].get());
            let (here, middle) = if across {
                (point.x, (a.right() + b.left()) / 2.0)
            } else {
                (point.y, (a.bottom() + b.top()) / 2.0)
            };
            if before(here, middle, last.and_then(|gap| gap.group).map(|old| old <= group)) {
                break;
            }
            group += 1;
        }
        let range = spec.range(group);
        let previous = last.filter(|gap| gap.group == Some(group));
        let at = range.clone().find(|&at| {
            before(point.y, self.rows[at].get().center().y, previous.map(|gap| gap.at <= at))
        }).unwrap_or(range.end);
        Some(Gap { group: Some(group), at })
    }
}

fn before(here: Pixels, middle: Pixels, earlier: Option<bool>) -> bool {
    match earlier {
        Some(true) => here < middle + px(3.0),
        Some(false) => here < middle - px(3.0),
        None => here < middle,
    }
}

impl GroupOrder {
    pub(super) fn watch(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let layout = Rc::clone(&self.layout);
        let this = cx.weak_entity();
        canvas(
            move |bounds, window, _| layout.visible.set(bounds.intersect(&window.content_mask().bounds)),
            move |_, (), window, _| {
                window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                    if phase.capture() {
                        let _ = this.update(cx, |this, cx| this.cancel(window, cx));
                    }
                });
            },
        ).absolute().inset_0()
    }

    pub(super) fn lift(&mut self, moving: &Moving, window: &mut Window, cx: &mut Context<Self>) {
        let id = &moving.0.id;
        let Some(at) = self.spec.rows.place(id) else { return };
        let group = home(&self.spec.groups, self.spec.total, at);
        let Some(origin) = self.spec.placement(id, Gap { group, at }) else { return };
        if !self.spec.editable(id) {
            return;
        }
        window.focus(&self.handle, cx);
        self.cursor = Some(Cursor::Row(id.clone()));
        let point = window.mouse_position();
        let place = self.places.at(&Piece::Pill(id.clone())).unwrap_or_default();
        self.drag = Some(Drag { origin, target: None, gap: None, from: at, size: place.size, grip: point - place.origin, looked: None });
        self.preview(point, cx);
        cx.notify();
    }

    pub(super) fn drag_over(&mut self, event: &DragMoveEvent<Moving>, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_none() || event.drag(cx).0.list != cx.entity_id() {
            return;
        }
        let point = event.event.position;
        if !self.handle.is_focused(window) || event.event.pressed_button != Some(MouseButton::Left) || !Bounds::new(Point::default(), window.viewport_size()).contains(&point) {
            self.cancel(window, cx);
            return;
        }
        self.preview(point, cx);
    }

    pub(super) fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_none() || !self.handle.is_focused(window) {
            return;
        }
        let point = window.mouse_position();
        let scrolled = self.spec.scroll.as_ref().map(gpui::ScrollHandle::offset).unwrap_or_default();
        let looked = self.drag.as_mut().and_then(|drag| drag.looked.replace((point, scrolled)));
        if self.spec.trays.is_empty() || looked != Some((point, scrolled)) {
            self.preview(point, cx);
        }
        let Some(scroll) = &self.spec.scroll else { return };
        let room = scroll.bounds();
        if !self.layout.visible.get().contains(&point) || !room.contains(&point) {
            return;
        }
        let Some(first) = self.layout.lanes.first() else { return };
        let Some(last) = self.layout.lanes.last() else { return };
        let by = if point.y < room.top() + px(EDGE) && first.get().top() < room.top() {
            px(PACE).min(room.top() - first.get().top())
        } else if point.y > room.bottom() - px(EDGE) && last.get().bottom() > room.bottom() {
            -px(PACE).min(last.get().bottom() - room.bottom())
        } else {
            return;
        };
        let mut now = scroll.offset();
        let next = (now.y + by).clamp(-scroll.max_offset().y.abs(), px(0.0));
        if now.y != next {
            now.y = next;
            scroll.set_offset(now);
            window.on_next_frame(|window, _| window.refresh());
        }
    }

    pub(super) fn gap_at(&self, point: Point<Pixels>) -> Option<Gap> {
        let drag = self.drag.as_ref()?;
        if self.spec.trays.is_empty() {
            return self.layout.gap(&self.spec, point, self.across, drag.gap);
        }
        self.tray_gap(point, point - drag.grip + gpui::point(drag.size.width / 2.0, drag.size.height / 2.0), drag.from)
    }

    pub(super) fn land(&self, drag: &Drag, window: &Window) {
        if !self.spec.trays.is_empty() {
            self.places.starts(Piece::Pill(drag.origin.id.clone()), Bounds::new(window.mouse_position() - drag.grip, drag.size));
        }
    }

    fn preview(&mut self, point: Point<Pixels>, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            return;
        }
        let (gap, landed) = self.target_at(point);
        self.aim(landed.map(|group| self.spec.groups[group].id.clone()), cx);
        let Some(drag) = &mut self.drag else { return };
        if gap == drag.gap {
            return;
        }
        drag.gap = gap;
        let target = gap.and_then(|gap| self.spec.placement(&drag.origin.id, gap)).filter(|target| *target != drag.origin);
        if target != drag.target {
            drag.target = target;
            cx.emit(OrderEvent::Preview(drag.target.clone().unwrap_or_else(|| drag.origin.clone())));
            cx.notify();
        }
    }

    pub(super) fn drop_here(&mut self, moving: &Moving, window: &mut Window, cx: &mut Context<Self>) {
        if moving.0.list != cx.entity_id() {
            return;
        }
        let gap = self.target_at(window.mouse_position()).0;
        let Some(drag) = self.drag.take() else { return };
        self.land(&drag, window);
        self.aim(None, cx);
        if !self.handle.is_focused(window) || moving.0.id != drag.origin.id || !gap.is_some_and(|gap| self.confirm(&drag.origin.id, gap, cx)) {
            cx.emit(OrderEvent::Cancel(drag.origin));
            cx.notify();
        }
    }

    pub(super) fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take() {
            self.land(&drag, window);
            self.aim(None, cx);
            cx.stop_active_drag(window);
            cx.emit(OrderEvent::Cancel(drag.origin));
            cx.notify();
        }
    }
}
