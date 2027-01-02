use std::{cell::Cell, rc::{Rc, Weak}, time::Instant};

use gpui::{App, BackgroundExecutor, Window};

use super::{is_measuring, within};

#[derive(Default)]
pub(super) struct History {
    sequence: Cell<u64>,
    open: Cell<usize>,
    changed_at: Cell<Option<Instant>>,
}

impl History {
    fn change(&self, open: usize, at: Instant) {
        self.open.set(open);
        self.sequence.set(self.sequence.get().wrapping_add(1));
        self.changed_at.set(Some(at));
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

    pub fn changed_at(&self, window: &Window, cx: &App) -> Option<Instant> {
        let history = self.history.upgrade()?;
        if !self.history.ptr_eq(&Self::take(window, cx).history) || history.sequence.get() == self.sequence {
            return None;
        }
        history.changed_at.get()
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

pub(crate) struct Picking {
    history: Weak<History>,
    clock: BackgroundExecutor,
}

impl Picking {
    pub(crate) fn start(window: &Window, cx: &App) -> Rc<Self> {
        let clock = cx.background_executor().clone();
        let at = clock.now();
        let history = within(window, cx, |room| {
            room.picking.change(room.picking.open.get() + 1, at);
            Rc::downgrade(&room.picking)
        });
        Rc::new(Self { history: history.unwrap_or_default(), clock })
    }

    pub(crate) fn current(self: &Rc<Self>) -> impl Fn() -> bool + Clone + use<> {
        let session = Rc::downgrade(self);
        move || session.strong_count() != 0
    }
}

impl Drop for Picking {
    fn drop(&mut self) {
        if let Some(history) = self.history.upgrade() {
            history.change(history.open.get() - 1, self.clock.now());
        }
    }
}

#[cfg(test)]
mod tests;
