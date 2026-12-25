use fuyu_plugin::Cx;

use crate::book::lock;
use crate::{Act, History, now};

impl History {
    pub(crate) fn pause(&mut self, paused: bool, cx: &mut Cx<Act>) {
        {
            let mut book = lock(&self.book);
            if paused {
                book.pause(None, now(cx));
            } else {
                book.resume();
            }
        }
        self.settle(cx);
    }

    pub(crate) fn toggle(&mut self, cx: &mut Cx<Act>) {
        let (loaded, paused) = {
            let book = lock(&self.book);
            (book.loaded, book.paused(now(cx)))
        };
        if loaded {
            self.pause(!paused, cx);
        } else {
            self.toggling = !self.toggling;
        }
    }
}
