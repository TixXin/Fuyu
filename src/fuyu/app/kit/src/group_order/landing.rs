use std::{cell::RefCell, rc::Rc};

use gpui::{Bounds, Context, Pixels, Point, SharedString, Window};

use crate::list::rows::Gap;

use super::{GroupOrder, OrderEvent, drag::Drag};

#[derive(Clone, Debug, PartialEq)]
pub struct Landing {
    pub at: Bounds<Pixels>,
    pub group: SharedString,
}

#[derive(Clone, Default)]
pub struct Landings(Rc<RefCell<Vec<Landing>>>);

impl Landings {
    pub fn set(&self, landings: Vec<Landing>) {
        let mut kept = self.0.borrow_mut();
        if *kept != landings {
            *kept = landings;
        }
    }

    fn find(&self, point: Point<Pixels>) -> Option<SharedString> {
        self.0.borrow().iter().find(|landing| landing.at.contains(&point)).map(|landing| landing.group.clone())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrderHint {
    Aim(Option<SharedString>),
}

impl GroupOrder {
    pub fn landings(&self) -> Landings {
        self.landings.clone()
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn drawn_at(&self, id: &SharedString) -> Option<Bounds<Pixels>> {
        if self.spec.trays.is_empty() {
            return self.layout.rows.get(self.spec.rows.place(id)?).map(std::cell::Cell::get);
        }
        self.places.at(&super::Piece::Pill(id.clone()))
    }

    pub(super) fn aim(&mut self, group: Option<SharedString>, cx: &mut Context<Self>) {
        if self.aimed != group {
            self.aimed.clone_from(&group);
            cx.emit(OrderHint::Aim(group));
            cx.notify();
        }
    }

    fn landing_at(&self, point: Point<Pixels>) -> Option<usize> {
        let group = self.landings.find(point)?;
        self.spec.groups.iter().position(|column| column.id == group)
    }

    fn landing_gap(&self, group: usize, drag: &Drag) -> Gap {
        if self.spec.range(group).contains(&drag.from) { Gap { group: Some(group), at: drag.from } } else { self.spec.end(group) }
    }

    pub(super) fn target_at(&self, point: Point<Pixels>) -> (Option<Gap>, Option<usize>) {
        if let Some(gap) = self.gap_at(point) {
            return (Some(gap), None);
        }
        let Some(drag) = &self.drag else { return (None, None) };
        match self.landing_at(point) {
            Some(group) => (Some(self.landing_gap(group, drag)), Some(group)),
            None => (None, None),
        }
    }

    pub(super) fn drop_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (gap, landed) = self.target_at(window.mouse_position());
        let Some(gap) = gap.filter(|_| landed.is_some()) else {
            self.cancel(window, cx);
            return;
        };
        let Some(drag) = self.drag.take() else { return };
        self.land(&drag, window);
        self.aim(None, cx);
        cx.stop_active_drag(window);
        if !self.handle.is_focused(window) || !self.confirm(&drag.origin.id, gap, cx) {
            cx.emit(OrderEvent::Cancel(drag.origin));
        }
        cx.notify();
    }
}
