use std::sync::Arc;

use super::{Queued, Status, Unit};
use crate::{News, board::{LineExpiry, LinePublisher}, lock};

#[cfg(test)]
mod tests;

impl Unit {
    pub(super) fn line_publisher(&self) -> Option<Box<LinePublisher>> {
        let package = self.package.as_ref()?;
        let launched = lock(&self.shared.launched);
        let run = launched.get(&self.id)?;
        run.matches(&self.status, self.run, package).then(|| Box::new(LinePublisher {
            run: Arc::downgrade(run),
            tx: self.tx.downgrade(),
        }))
    }

    pub(super) fn owns_line(&self, expiry: &LineExpiry) -> bool {
        if !self.open() || self.copy.is_none() || self.is_closing() || self.trial.is_some() || self.rest.is_some() {
            return false;
        }
        let Some(package) = &self.package else { return false };
        let book = lock(&self.shared.book);
        let Some(unit) = book.units.get(&self.id) else { return false };
        let Some(entry) = book.roster.plugins.get(&*self.id) else { return false };
        book.roster.on(&self.id) && entry.updating.is_none()
            && !unit.tx.is_closed() && unit.tx.same_channel(&self.tx)
            && Arc::ptr_eq(&unit.status, &self.status) && matches!(*lock(&self.status), Status::Running)
            && package.code.is_some() && package.id == self.id && package.manifest.id == self.id.as_ref()
            && package.manifest.version == entry.version && package.manifest.runtime == entry.runtime
            && package.folder == self.shared.packages().join(&entry.folder)
            && book.packages.get(&self.id).is_some_and(|installed| Arc::ptr_eq(installed, package))
            && expiry.active(&self.shared).is_some_and(|run| run.matches(&self.status, self.run, package))
            && expiry.current(&self.shared.board, &self.id, self.run)
    }

    pub(super) fn enqueue_line_expiry(&mut self, expiry: LineExpiry) {
        if self.owns_line(&expiry) {
            self.queue.push_back(Queued::LineExpired(expiry));
        }
    }

    pub(super) fn discard_line_expiries(&mut self) {
        self.queue.retain(|queued| !matches!(queued, Queued::LineExpired(_)));
    }

    pub(super) fn finish_line_refresh(&self) {
        for surface in self.shared.board.finish_line_refresh(&self.id) {
            self.shared.tell(News::Placed { plugin: self.id.clone(), surface });
        }
    }

    pub(super) fn recheck_lines(&self, texts: &mut Vec<String>, expiries: Vec<(usize, LineExpiry)>) {
        for (index, expiry) in expiries.into_iter().rev() {
            if !self.owns_line(&expiry) {
                texts.remove(index);
            }
        }
    }
}
