use std::rc::Rc;

use crate::screen::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Island,
    Popup,
    Pin,
    Taskbar,
    Desktop,
}

impl Kind {
    pub(crate) fn is_quiet(self) -> bool {
        self != Self::Pin
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tint {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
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
    Pressed(Point),
    FrontChanged,
    ComfortChanged,
}

pub type Told = Rc<dyn Fn(Moment)>;
