use gpui::{Context, EventEmitter, Pixels, Window};

use super::Grid;
use crate::list::{TailChanged, TailSnapshot, visibility::{Source, TailView, Watch}};

impl EventEmitter<TailChanged> for Grid {}

impl Grid {
    pub fn tail_visibility(&self, window: &Window) -> TailSnapshot {
        self.tail.read(window, &self.state, self.source())
    }

    pub fn box_height(&self) -> Pixels {
        self.state.viewport_bounds().size.height
    }

    pub fn set_tallest(&mut self, tallest: f32, cx: &mut Context<Self>) {
        if self.spec.tallest.replace(tallest) != Some(tallest) {
            cx.notify();
        }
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
