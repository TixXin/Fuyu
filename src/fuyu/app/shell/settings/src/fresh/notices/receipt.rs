use super::{Attempt, Change, NoticeReceipt, NoticeSaveError, Setting, Snapshot, Source, Word};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Issue {
    Blocked(Word),
    SelectionChanged,
    Reported(NoticeReceipt),
    Reviewed(NoticeReceipt),
}

pub(super) type Outcome = Result<NoticeReceipt, Issue>;

impl Attempt {
    pub(super) fn can_retry(&self, snapshot: &Snapshot) -> bool {
        let Some(Err(Issue::Reported(NoticeReceipt::Rejected(reason)))) = self.result else { return false };
        matches!(reason, NoticeSaveError::WriteFailed | NoticeSaveError::Unavailable)
            && self.change.same_original(snapshot)
    }
}

impl Change {
    pub(super) fn original(&self) -> Setting {
        self.target.current(&self.from.notices().0)
    }

    pub(super) fn same_original(&self, snapshot: &Snapshot) -> bool {
        let Some(now) = &snapshot.raw else { return false };
        if snapshot.check(self).is_err() {
            return false;
        }
        match self.target {
            Setting::Seconds(_) => self.from.panel_seconds() == now.panel_seconds() && self.from.mode() == now.mode(),
            Setting::Paused(_) => self.from.paused() == now.paused(),
            Setting::Mode(_) => self.from.mode() == now.mode(),
            _ => self.original().matches(&snapshot.values),
        }
    }

    pub(super) fn applied(&self, latest: &Snapshot) -> bool {
        latest.check(self).is_ok() && latest.matches(&self.target)
            && latest.raw.as_ref().is_some_and(|after| self.from.check_applied(after, &self.target.edit()).is_ok())
    }

    pub(super) fn run(&self, source: &dyn Source) -> (Outcome, Snapshot) {
        if matches!(self.target, Setting::Seconds(_)) {
            let latest = Snapshot::read(source);
            if let Err(reason) = latest.check(self) {
                return (Err(Issue::Blocked(reason)), latest);
            }
        }
        let receipt = source.edit_notices_with_receipt(&self.from, &self.target.edit());
        let latest = Snapshot::read(source);
        let verified = matches!(receipt, NoticeReceipt::Written(Ok(())) | NoticeReceipt::Unchanged)
            && self.applied(&latest);
        let result = if verified { Ok(receipt) } else { Err(Issue::Reported(receipt)) };
        (result, latest)
    }
}
