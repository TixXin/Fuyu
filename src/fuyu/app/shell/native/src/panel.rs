use std::{cell::Cell, hash::{BuildHasher, RandomState}, rc::Rc};

use crate::screen::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Island,
    Popup,
    Normal,
    Label,
    Pin,
    Taskbar,
    Desktop,
}

impl Kind {
    pub(crate) fn is_quiet(self) -> bool {
        !matches!(self, Self::Pin | Self::Normal)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glazing {
    pub liquid: bool,
    pub dark: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    at: Point,
    watch: PressWatch,
    target: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PressWatch {
    source: u64,
    turn: u64,
}

impl PressWatch {
    pub(crate) fn pressed(self, at: Point, target: u64) -> Moment {
        Moment::Pressed(Press { at, watch: self, target })
    }
}

pub(crate) struct Presses {
    source: u64,
    last: Cell<u64>,
    active: Cell<Option<(PressWatch, u64)>>,
    retry_stop: Cell<bool>,
}

impl Presses {
    pub(crate) fn new() -> Self {
        Self {
            source: RandomState::new().hash_one(()),
            last: Cell::new(0),
            active: Cell::new(None),
            retry_stop: Cell::new(false),
        }
    }

    pub(crate) fn current(&self) -> Option<(PressWatch, u64)> {
        self.active.get()
    }

    pub(crate) fn retarget(&self) {
        if let Some((watch, target)) = self.current() {
            self.active.set(Some((watch, target.wrapping_add(1))));
        }
    }

    pub(crate) fn position(&self, press: Press) -> Option<Point> {
        (self.current() == Some((press.watch, press.target))).then_some(press.at)
    }

    pub(crate) fn follow(&self, on: bool, change: impl FnOnce(Option<PressWatch>) -> bool) -> bool {
        if !on {
            if self.active.take().is_none() && !self.retry_stop.get() {
                return true;
            }
            let stopped = change(None);
            self.retry_stop.set(!stopped);
            return stopped;
        }
        if self.current().is_some() {
            return true;
        }
        let Some(turn) = self.last.get().checked_add(1) else { return false };
        self.last.set(turn);
        let watch = PressWatch { source: self.source, turn };
        if !change(Some(watch)) {
            return false;
        }
        self.retry_stop.set(false);
        self.active.set(Some((watch, 0)));
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moment {
    Activated,
    Deactivated,
    Rescaled(f32),
    ScreensChanged,
    SessionEnding,
    SessionStays,
    SessionOver,
    Resumed,
    SpaceChanged,
    AskedToClose,
    Pressed(Press),
    FrontChanged,
    ComfortChanged,
}

pub type Told = Rc<dyn Fn(Moment)>;
