use std::{cell::RefCell, rc::Rc};

use app_shell_core::open::{
    heading::{Heading, Intent, RECHECK_MS, Sample, open_delay},
    linger::Bounds,
};

use gpui::{Pixels, Point};

use super::{Face, Island};

pub(crate) type Buttons = Rc<RefCell<Vec<Bounds>>>;

#[derive(Default)]
pub(super) struct Aiming {
    heading: Heading,
    entered: Option<f64>,
    pub buttons: Buttons,
}

impl Island {
    pub(crate) fn on_button(&self, at: Point<Pixels>) -> bool {
        let at = (f64::from(f32::from(at.x)), f64::from(f32::from(at.y)));
        let buttons = self.aiming.buttons.borrow();
        buttons.iter().any(|button| button.contains(at))
    }

    pub(super) fn aimed(&mut self, (x, y): (f64, f64), at: f64) {
        self.aiming.heading.moved(Sample { x, y, at });
    }

    pub(super) fn entered(&mut self, inside: bool, at: f64) {
        self.aiming.entered = inside.then_some(at);
        if !inside {
            self.aiming.heading.reset();
        }
    }

    pub(super) fn opens_after(&self) -> f64 {
        let has_buttons = self.face == Face::Bar && !self.aiming.buttons.borrow().is_empty();
        open_delay(self.settings.open_delay_ms, has_buttons, 0.0)
    }

    pub(super) fn aiming_holds(&self, at: f64) -> bool {
        let Aiming {
            heading,
            entered,
            buttons,
        } = &self.aiming;
        self.face == Face::Bar && heading.intent(&buttons.borrow(), *entered, at) != Intent::Body
    }

    pub(super) fn is_aiming(&self, at: f64) -> bool {
        self.session.opens_at().is_some_and(|due| at >= due) && self.aiming_holds(at)
    }

    pub(super) fn looks_again_at(&self, at: f64) -> f64 {
        at + self.settings.open_delay_ms.max(RECHECK_MS)
    }
}
