use std::{cell::Cell, rc::Rc};

use app_shell_core::settings::PowerMode;
use gpui::{Context, Entity, WeakEntity};

use super::Island;
use crate::board::Board;

pub(super) struct Binding {
    board: WeakEntity<Board>,
    reduced: Rc<Cell<bool>>,
}

impl Island {
    pub(super) fn power(&self) -> PowerMode {
        if self.low_power {
            PowerMode::Saver
        } else {
            self.settings.power_mode
        }
    }

    fn home_reduced(&self) -> bool {
        self.settings.motion.reduced || self.power() == PowerMode::Saver
    }

    pub(crate) fn sample_low_power(&mut self, low_power: bool, cx: &mut Context<Self>) {
        if self.low_power != low_power {
            self.low_power = low_power;
            self.sync_home_motion(cx);
        }
    }

    pub fn bind_home_motion(&mut self, board: &Entity<Board>, cx: &mut Context<Self>) {
        if self.picture.is_some() || board.read(cx).is_picture() {
            return;
        }
        if let Some(binding) = &self.home_motion
            && board.read(cx).follows_motion(&binding.reduced)
        {
            return;
        }
        let reduced = Rc::new(Cell::new(self.home_reduced()));
        board.update(cx, |board, cx| board.bind_motion(&reduced, cx));
        self.home_motion = Some(Binding { board: board.downgrade(), reduced });
    }

    pub(super) fn sync_home_motion(&self, cx: &mut Context<Self>) {
        let Some(binding) = &self.home_motion else { return };
        let reduced = self.home_reduced();
        if binding.reduced.replace(reduced) == reduced {
            return;
        }
        drop(binding.board.update(cx, |board, cx| {
            if board.follows_motion(&binding.reduced) {
                board.motion_changed(cx);
            }
        }));
    }
}
