use std::{cell::RefCell, rc::Rc};

use app_shell_core::open::{
    collapse::Trigger,
    heading::{Heading, HoverWait, Sample, is_on, open_delay},
    linger::Bounds,
};

use gpui::{App, Context, Pixels, Point, Window};

use super::{Face, Island, now};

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

    pub(super) fn aim_wait(&self, at: f64) -> Option<HoverWait> {
        if self.face != Face::Bar {
            return None;
        }
        let Aiming {
            heading,
            entered,
            buttons,
        } = &self.aiming;
        heading.wait(&buttons.borrow(), *entered, at)
    }

    pub(crate) fn aim_changed(&self, cx: &App) -> bool {
        if self.picture.is_some() || !self.session.is_hovering() {
            return false;
        }
        if self.face == Face::Peek {
            return self.peek_expand_changed();
        }
        if self.face != Face::Bar {
            return false;
        }
        let waiting = match self.settings.trigger {
            Trigger::Hover => self.session.opening(),
            Trigger::Preview => self.peek.opening,
            Trigger::Click => None,
        };
        match waiting {
            Some(HoverWait::Button) => self.aiming.heading.current().is_some_and(|at| {
                !is_on(&self.aiming.buttons.borrow(), at.x, at.y)
            }),
            Some(HoverWait::Direction(_)) => {
                !matches!(self.aim_wait(now(cx)), Some(HoverWait::Direction(_)))
            }
            _ => false,
        }
    }

    pub(crate) fn resume_aim(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.aim_changed(cx) {
            return false;
        }
        if !self.pointer_is_inside() {
            self.pointer_moved(self.spot, window, cx);
            return true;
        }
        let at = now(cx);
        if self.face == Face::Peek {
            self.sync_peek_expand(at);
            self.schedule(window, cx);
            return true;
        }
        let due = HoverWait::Delay(at);
        match self.settings.trigger {
            Trigger::Hover => self.session.wait_to_open(due),
            Trigger::Preview => {
                self.peek_moved(self.spot, true, at);
                self.peek.opening = Some(due);
            }
            Trigger::Click => return false,
        }
        self.tick(window, cx);
        true
    }
}
