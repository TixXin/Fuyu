use fuyu_api::{Point, Surface};
use tokio::time::Instant;

use super::{News, Unit, heard::Held};

#[cfg(test)]
mod tests;

impl Unit {
    pub(super) fn replace_trails(&mut self, held: Option<&Held>) {
        let removed = self.shared.board.take_old_trails(&self.id, |at| held.is_some_and(|batch| batch.posts(at)));
        if !removed.is_empty() {
            self.trail_deadline = self.shared.board.next_trail(&self.id);
            for surface in removed {
                self.shared.tell(News::Placed { plugin: self.id.clone(), surface });
            }
        }
    }

    pub(super) fn trail_changed(&mut self, surface: &Surface) {
        if surface.point == Point::Collapsed {
            self.trail_deadline = self.shared.board.next_trail(&self.id);
        }
    }

    pub(super) fn expire_trails(&mut self, now: Instant) {
        while let Some(due) = self.trail_deadline.take_if(|due| due.at <= now) {
            let expired = self.shared.board.expire_trail(due, now);
            self.trail_deadline = self.shared.board.next_trail(&self.id);
            if let Some(surface) = expired {
                self.shared.tell(News::Placed { plugin: self.id.clone(), surface });
            }
        }
    }
}
