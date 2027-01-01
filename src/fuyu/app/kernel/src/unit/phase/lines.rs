use std::collections::BTreeSet;

use fuyu_api::{Outbound, Point};

use crate::unit::{Unit, heard::Held};

impl Unit {
    pub(super) fn replay_accepted(&mut self, held: Held) {
        let mut lines = self.shared.board.accept_lines(&self.id, self.run, |at| held.posts(at));
        let mut seen_lines = BTreeSet::new();
        for message in held.messages() {
            let first_line_put = matches!(&message, Outbound::Put { surface, .. }
                if surface.point == Point::Line && seen_lines.insert(surface.clone()));
            if first_line_put || !self.shows_it_already(&message) {
                self.obey_with_lines(message, Some(&mut lines));
            }
        }
        let declared = self.declared_banners();
        let gone = lines.finish(&self.shared.board, |at| {
            at.point == Point::Banner && declared.contains(&at.id)
        });
        self.report_removals(gone);
    }
}
