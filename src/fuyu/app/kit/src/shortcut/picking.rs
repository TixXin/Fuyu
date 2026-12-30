use std::{cell::Cell, rc::{Rc, Weak}};

use gpui::{App, Window};

use super::{is_measuring, within};

#[derive(Default)]
pub(super) struct History {
    sequence: Cell<u64>,
    open: Cell<usize>,
}

impl History {
    fn change(&self, open: usize) {
        self.open.set(open);
        self.sequence.set(self.sequence.get().wrapping_add(1));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuActivity {
    Idle,
    Open,
    Changed,
    Invalid,
}

#[derive(Clone, Default)]
pub struct MenuSample {
    history: Weak<History>,
    sequence: u64,
}

impl MenuSample {
    pub fn take(window: &Window, cx: &App) -> Self {
        if !crate::theme::lively(cx) {
            return Self::default();
        }
        within(window, cx, |room| {
            if room.measuring {
                return Self::default();
            }
            Self {
                history: Rc::downgrade(&room.picking),
                sequence: room.picking.sequence.get(),
            }
        }).unwrap_or_default()
    }

    pub fn sequence(&self) -> Option<u64> {
        self.history.upgrade().map(|_| self.sequence)
    }

    pub fn check(&self, window: &Window, cx: &App) -> MenuActivity {
        let Some(history) = self.history.upgrade() else {
            return MenuActivity::Invalid;
        };
        if !self.history.ptr_eq(&Self::take(window, cx).history) {
            MenuActivity::Invalid
        } else if history.open.get() != 0 {
            MenuActivity::Open
        } else if history.sequence.get() != self.sequence {
            MenuActivity::Changed
        } else {
            MenuActivity::Idle
        }
    }
}

pub(crate) fn interactive(window: &Window, cx: &App) -> bool {
    crate::theme::lively(cx) && !is_measuring(window, cx)
}

pub(crate) struct Picking(Weak<History>);

impl Picking {
    pub(crate) fn start(window: &Window, cx: &App) -> Rc<Self> {
        let history = within(window, cx, |room| {
            room.picking.change(room.picking.open.get() + 1);
            Rc::downgrade(&room.picking)
        });
        Rc::new(Self(history.unwrap_or_default()))
    }

    pub(crate) fn current(self: &Rc<Self>) -> impl Fn() -> bool + Clone + use<> {
        let session = Rc::downgrade(self);
        move || session.strong_count() != 0
    }
}

impl Drop for Picking {
    fn drop(&mut self) {
        if let Some(history) = self.0.upgrade() {
            history.change(history.open.get() - 1);
        }
    }
}

#[cfg(test)]
mod tests;
