use std::sync::Arc;

use gpui::SharedString;

use super::{Change, NoticeSnapshot, Page, Snapshot};
use crate::fresh::undo::MOST;

pub(super) type Record = (SharedString, Change);

impl Page {
    pub(in crate::fresh) fn leave(&mut self) {
        self.revision += 1;
        self.focus.cancel();
    }

    pub(in crate::fresh) fn undo_stamp(&self) -> Option<u64> {
        let (key, _) = self.undo.as_ref()?;
        (!self.reading && !self.pending() && self.focus.issue(key).is_none()).then_some(self.order)
    }

    pub(super) fn push_older(&mut self, prior: Record) {
        self.insert(self.order, prior);
    }

    fn insert(&mut self, stamp: u64, prior: Record) {
        let at = self.older.partition_point(|(order, _)| *order <= stamp);
        self.older.insert(at, (stamp, prior));
        if self.older.len() > MOST {
            self.older.remove(0);
        }
    }

    pub(super) fn retire(&mut self, key: &SharedString, change: &Change) {
        let matches = |(saved, prior): &Record| saved == key && Arc::ptr_eq(&prior.from, &change.from);
        self.undo.take_if(|entry| matches(entry));
        self.older.retain(|(_, entry)| !matches(entry));
    }

    pub(super) fn record(&mut self, stamp: u64, key: &SharedString, change: &Change, after: &Arc<NoticeSnapshot>) {
        if change.undo {
            self.retire(key, change);
            return;
        }
        let next = (key.clone(), Change { from: Arc::clone(after), target: change.original(), undo: true });
        if self.undo.is_some() && stamp < self.order {
            self.insert(stamp, next);
            return;
        }
        if let Some(prior) = self.undo.replace(next) {
            self.push_older(prior);
        }
        self.order = stamp;
    }

    pub(super) fn refresh_undo(&mut self, snapshot: &Snapshot) {
        if snapshot.problem().is_some() {
            if let Some(prior) = self.undo.take() {
                self.push_older(prior);
            }
            return;
        }
        let stands = |(_, change): &Record| change.same_original(snapshot);
        self.undo = self.undo.take().filter(stands);
        while self.undo.is_none() && let Some((stamp, prior)) = self.older.pop() {
            self.order = stamp;
            self.undo = Some(prior).filter(stands);
        }
    }
}
