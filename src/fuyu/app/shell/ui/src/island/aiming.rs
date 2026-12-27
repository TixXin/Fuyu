use std::{cell::RefCell, rc::Rc};

use app_shell_core::{
    bar::column::{ROW_GAP, ROW_HEIGHT},
    open::{
        collapse::Trigger,
        heading::{HoverWait, is_within},
        linger::Bounds,
    },
    place::SIDE_COLUMN_WIDTH,
};

use gpui::{Context, Pixels, Point, Window};

use super::{Face, Island, now};
use crate::bar::{GAP, ITEM_HEIGHT};

pub(crate) type Buttons = Rc<RefCell<Vec<Bounds>>>;

#[derive(Default)]
pub(super) struct Aiming {
    pub buttons: Buttons,
}

impl Island {
    pub(crate) fn on_button(&self, at: Point<Pixels>) -> bool {
        let at = (f64::from(f32::from(at.x)), f64::from(f32::from(at.y)));
        let buttons = self.aiming.buttons.borrow();
        buttons.iter().any(|button| button.contains(at))
    }

    pub(super) fn rests_on_button(&self) -> bool {
        let scale = self.settings.collapsed_scale;
        let reach = if self.shows_column() {
            ((SIDE_COLUMN_WIDTH - ROW_HEIGHT) / 2.0 * scale, ROW_GAP / 2.0 * scale)
        } else {
            let above = (self.bar_height() - f64::from(ITEM_HEIGHT) * scale) / 2.0;
            (GAP / 2.0 * scale, above.max(0.0))
        };
        self.spot
            .is_some_and(|at| is_within(&self.aiming.buttons.borrow(), at, reach))
    }

    pub(super) fn aim_wait(&self) -> Option<HoverWait> {
        (self.face == Face::Bar && self.rests_on_button()).then_some(HoverWait::Button)
    }

    pub(crate) fn aim_changed(&self) -> bool {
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
        waiting == Some(HoverWait::Button) && self.spot.is_some() && !self.rests_on_button()
    }

    pub(crate) fn resume_aim(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.aim_changed() {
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
