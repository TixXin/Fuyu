use std::sync::Arc;

use gpui::SharedString;

use super::{Attempt, Change, Issue, NoticeReceipt, Page, Snapshot, mode_option};
use crate::{NoticeAction, NoticeSnapshot, Word};

impl Change {
    pub(super) fn action(&self, previous: Option<&Attempt>, confirmed: bool) -> NoticeAction {
        let retry = previous.is_some_and(|attempt| {
            matches!(attempt.result, Some(Err(Issue::Reported(NoticeReceipt::Rejected(_)))))
                && attempt.change.undo == self.undo
                && attempt.change.target == self.target
                && Arc::ptr_eq(&attempt.change.from, &self.from)
        });
        match (self.undo, confirmed, retry) {
            (true, true, _) => NoticeAction::ConfirmUndo,
            (false, true, _) => NoticeAction::ConfirmChange,
            (true, _, true) => NoticeAction::RetryUndo,
            (false, _, true) => NoticeAction::RetryChange,
            (true, _, _) => NoticeAction::Undo,
            (false, _, _) => NoticeAction::Change,
        }
    }
}

impl Page {
    pub(super) fn discard_reply(&mut self, key: &SharedString) {
        self.saving.remove(key);
        self.focus.forget(key);
        if let Some(attempt) = self.attempts.remove(key) && attempt.change.undo {
            self.retire(key, &attempt.change);
        }
        self.revision += 1;
    }
}

impl Snapshot {
    pub(in crate::fresh) fn mode_name(mode: super::Mode) -> Word {
        mode_option(mode).1
    }

    pub(in crate::fresh) fn notice_values(&self) -> Option<&NoticeSnapshot> {
        self.raw.as_deref()
    }
}
