use std::{cell::RefCell, rc::Rc};

use gpui::{App, Bounds, Context, Pixels, Point, SharedString, Task, Window};

use crate::{Theme, list::rows::{Gap, home}, tween::Tween};

use super::{Cursor, GroupOrder, OrderEvent, drag::Drag};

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Lit {
    Row(SharedString),
}

pub(super) struct Flash {
    lit: Lit,
    glow: Tween,
    turn: u64,
    _fade: Task<()>,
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

    pub fn pick(&mut self, id: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.spec.disabled || self.drag.is_some() {
            return;
        }
        let Some(at) = self.spec.rows.place(id) else { return };
        if home(&self.spec.groups, self.spec.total, at).is_some_and(|group| !self.seen(group).contains(&at)) {
            self.unfolded = true;
        }
        self.cursor = Some(Cursor::Row(id.clone()));
        self.reveal = true;
        window.focus(&self.handle, cx);
        self.flash(Lit::Row(id.clone()), cx);
    }

    pub fn flash_row(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        if self.drag.is_none() && self.spec.rows.place(id).is_some() {
            self.flash(Lit::Row(id.clone()), cx);
        }
    }

    fn flash(&mut self, lit: Lit, cx: &mut Context<Self>) {
        self.turns += 1;
        let turn = self.turns;
        let at = self.flashes.iter().position(|flash| flash.lit == lit);
        let mut glow = at.map_or(Tween::new(0.0), |at| self.flashes.remove(at).glow);
        glow.aim(1.0, cx);
        let hold = Theme::of(cx).motion.slow;
        let fade = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(hold).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(flash) = this.flashes.iter_mut().find(|flash| flash.turn == turn) {
                    flash.glow.travel(0.0, cx);
                    cx.notify();
                }
            });
        });
        self.flashes.push(Flash { lit, glow, turn, _fade: fade });
        cx.notify();
    }

    pub(super) fn glow_of(&self, lit: &Lit, window: &Window, cx: &App) -> f32 {
        self.flashes.iter().find(|flash| flash.lit == *lit).map_or(0.0, |flash| flash.glow.now(window, cx).clamp(0.0, 1.0))
    }

    pub(super) fn settle_flashes(&mut self, window: &Window, cx: &App) {
        self.flashes.retain(|flash| flash.glow.target() > 0.0 || flash.glow.now(window, cx) > 0.0);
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
