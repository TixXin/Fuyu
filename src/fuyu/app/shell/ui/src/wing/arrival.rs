use std::{
    cell::Cell,
    rc::{Rc, Weak},
};

use app_shell_core::wing::{View, Wing};
use app_shell_native::Reason;
use gpui::{Bounds, Div, IntoElement, Pixels, SharedString, Styled, WeakEntity, Window, canvas, px};

use super::{PageEntry, SideWing};
use crate::Standing;

mod tray;
use tray::Tray;

pub(super) enum Loan {
    Touch,
    Open,
    Page(Rc<Target>),
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) key: SharedString,
    plugin: SharedString,
}

impl Target {
    pub(super) fn of(page: &PageEntry) -> Self {
        Self {
            key: page.key.clone(),
            plugin: page.plugin.clone(),
        }
    }

    fn present(&self, pages: &[PageEntry]) -> bool {
        pages
            .iter()
            .find(|page| page.key == self.key)
            .is_some_and(|page| page.plugin == self.plugin)
    }
}

struct Before {
    view: Wing,
    page: Option<Target>,
}

pub(super) struct Arrival {
    target: Rc<Target>,
    before: Before,
    tray: Option<Tray>,
}

impl SideWing {
    pub(super) fn begin_arrival(&mut self, key: &SharedString, by_user: bool) -> bool {
        let Some(page) = self.pages.iter().find(|page| page.key == *key) else {
            return false;
        };
        let target = Target::of(page);
        if !by_user && self.arrival.as_ref().is_some_and(|last| {
            *last.target == target && !matches!(last.tray, Some(Tray::Withdrawn))
        }) {
            return false;
        }
        let before = match self.arrival.take() {
            Some(last) => last.before,
            None => Before {
                view: self.view.clone(),
                page: self.active().map(Target::of),
            },
        };
        self.loan = None;
        self.wants_keyboard = by_user && !cfg!(target_os = "macos");
        self.arrival = Some(Arrival {
            target: Rc::new(target),
            before,
            tray: None,
        });
        true
    }

    pub(super) fn cancel_arrival(&mut self) {
        self.arrival = None;
        self.cancel_keyboard();
    }

    pub(super) fn cancel_page_request(&mut self) {
        self.arrival = None;
        self.wants_keyboard = false;
        if !matches!(self.loan.as_deref(), Some(Loan::Touch)) {
            self.loan = None;
        }
    }

    pub(super) fn cancel_keyboard(&mut self) {
        self.loan = None;
        self.wants_keyboard = false;
    }

    pub(super) fn recheck_arrival(&mut self) {
        if let Some(Loan::Page(loan)) = self.loan.as_deref()
            && self.showing().is_none_or(|(page, _)| page != **loan)
        {
            self.loan = None;
        }
        if self.arrival.as_ref().is_some_and(|next| {
            matches!(next.tray, Some(Tray::Withdrawn))
                && self.active().is_none_or(|page| Target::of(page) != *next.target)
        }) {
            self.cancel_arrival();
            return;
        }
        let Some(arrival) = self.arrival.take_if(|next| {
            !next.target.present(&self.pages) || next.stuck_in_tray(&self.pages)
        }) else {
            return;
        };
        self.restore_arrival(arrival);
    }

    fn restore_arrival(&mut self, mut arrival: Arrival) {
        self.seen_retired |= self.seen.as_ref() == Some(arrival.target.as_ref());
        self.cancel_keyboard();
        let before = &arrival.before;
        self.page = before
            .page
            .as_ref()
            .filter(|old| old.present(&self.pages))
            .map(|old| old.key.clone());
        self.view = before.view.clone();
        self.view.forget_pointer();
        let pinned = self.settings.side(self.edge).pinned;
        if pinned && arrival.tray.is_some() {
            self.view.show_page();
        }
        let rejected = arrival.tray.is_some() && self.view.view() == View::Drawer
            && self.active().is_some_and(|page| Target::of(page) == *arrival.target);
        let missing = self.view.view() == View::Drawer && self.page.is_none();
        if !pinned && (self.view.view() == View::Handle || missing || rejected) {
            self.view.close_at(self.visible() && self.over_handle());
        } else if rejected {
            arrival.tray = Some(Tray::Withdrawn);
            self.arrival = Some(arrival);
        }
    }

    pub(super) fn reset_frame(&mut self) {
        self.cancel_keyboard();
        let hidden = !self.visible();
        if let Some(arrival) = &mut self.arrival {
            arrival.target = Rc::new((*arrival.target).clone());
            if hidden && let Some(Tray::Waiting(turn)) = &mut arrival.tray {
                *turn = Rc::new(());
            }
        }
    }

    fn accepts_frame(&self, target: &Target, window: &Window) -> bool {
        self.drawer.window() == Some(window.window_handle())
            && window.is_visible()
            && self.drawer.placing.is_none()
            && self.ground.is_some()
            && !self.seen_retired
            && self.seen.as_ref() == Some(target)
            && self.showing().is_some_and(|(page, _)| page == *target)
    }

    pub(super) fn page_frame(&self, wing: &WeakEntity<Self>, window: &Window) -> Option<Frame> {
        let arrival = self.arrival.as_ref()?;
        if arrival.tray.is_some() {
            return None;
        }
        let target = &arrival.target;
        self.accepts_frame(target, window).then(|| Frame {
            wing: wing.clone(),
            target: Rc::downgrade(target),
            bounds: Rc::default(),
        })
    }

    fn painted(&mut self, target: Rc<Target>, window: &Window, empty: bool) {
        if self.accepts_frame(&target, window) && self.finish_frame(&target, empty) {
            self.borrow_keyboard(Loan::Page(target));
        }
    }

    fn finish_frame(&mut self, target: &Rc<Target>, empty: bool) -> bool {
        let Some(pending) = &self.arrival else { return false };
        if pending.tray.is_some() || !Rc::ptr_eq(&pending.target, target) {
            return false;
        }
        let keyboard = std::mem::take(&mut self.wants_keyboard);
        if empty {
            return false;
        }
        self.arrival = None;
        keyboard
    }

    pub(super) fn awaits_tray_arrival(&self) -> bool {
        self.arrival
            .as_ref()
            .is_some_and(|arrival| matches!(arrival.tray, Some(Tray::Waiting(_))))
    }

    pub(super) fn has_tray_arrival(&self) -> bool {
        self.arrival.as_ref().is_some_and(|arrival| arrival.tray.is_some())
    }

    pub(super) fn keyboard_after_placement(&mut self) {
        if self.has_tray_arrival() {
            return;
        }
        let waits = self.active().is_some_and(|page| page.standing != Standing::Ready);
        if self.wants_keyboard && (self.arrival.is_none() || waits) {
            self.borrow_keyboard(Loan::Open);
        }
    }

    pub(super) fn borrow_keyboard(&mut self, request: Loan) {
        if !self.drawer.visible() || self.drawer.placing.is_some() {
            return;
        }
        self.wants_keyboard = false;
        if let Some(made) = &self.drawer.made && let Some(panel) = &made.panel {
            let current = made.current();
            let loan = Rc::downgrade(self.loan.insert(Rc::new(request)));
            panel.soon(move |panel| {
                if current() && loan.upgrade().is_some() && panel.alive() && panel.visible() {
                    _ = panel.take_keyboard(Reason::Asked);
                }
            });
        }
    }
}

pub(super) struct Frame {
    wing: WeakEntity<SideWing>,
    target: Weak<Target>,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Frame {
    pub(super) fn measure(&self, body: Div) -> Div {
        let bounds = self.bounds.clone();
        body.on_children_prepainted(move |children, _, _| bounds.set(children.first().copied()))
    }

    pub(super) fn finish(&self) -> impl IntoElement + use<> {
        let (wing, target, bounds) = (self.wing.clone(), self.target.clone(), self.bounds.clone());
        canvas(
            |_, _, _| (),
            move |body, (), window, cx| {
                let Some(page) = bounds.take() else { return };
                let clip = body
                    .intersect(&window.content_mask().bounds)
                    .intersect(&window.fully_visible_bounds());
                if clip.size.width <= px(0.0) || clip.size.height <= px(0.0) {
                    return;
                }
                let empty = page.size.width <= px(0.0) || page.size.height <= px(0.0);
                if (empty || page.intersects(&clip)) && let Some(target) = target.upgrade() {
                    drop(wing.update(cx, |wing, _| wing.painted(target, window, empty)));
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }
}
