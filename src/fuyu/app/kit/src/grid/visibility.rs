use gpui::{EventEmitter, Window};

use super::Grid;
use crate::list::{TailChanged, TailSnapshot, visibility::{Source, TailView, Watch}};

impl EventEmitter<TailChanged> for Grid {}

impl Grid {
    pub fn tail_visibility(&self, window: &Window) -> TailSnapshot {
        self.tail.read(window, &self.state, self.source())
    }
}

impl TailView for Grid {
    fn watch(&mut self) -> &mut Watch {
        &mut self.tail
    }

    fn source(&self) -> Source {
        if self.columns == 0 && self.spec.total != 0 {
            return Source::Waiting;
        }
        self.tail.source(&self.held)
    }
}
