use super::{Attempt, Change, NoticeReceipt, NoticeSaveError, Setting, Snapshot, Source, Word};
use crate::{NoticeEdit, NoticeRequest};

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
        self.verify(latest, &self.target.edit()).is_ok()
    }

    fn verify(&self, latest: &Snapshot, edit: &NoticeEdit) -> Result<(), NoticeSaveError> {
        let after = latest.raw.as_ref().ok_or(NoticeSaveError::Unavailable)?;
        self.from.check_applied(after, edit)?;
        latest.check(self).map_err(|reason| match reason {
            Word::NoticeInvalid | Word::NoticeSecondsInvalid => NoticeSaveError::InvalidData,
            Word::NoticeDurationFirst | Word::NoticeReplaced => NoticeSaveError::Conflict,
            _ => NoticeSaveError::Unavailable,
        })?;
        latest.matches(&self.target).then_some(()).ok_or(NoticeSaveError::Conflict)
    }

    #[cfg(test)]
    pub(super) fn run(&self, source: &dyn Source) -> (Outcome, Snapshot) {
        self.run_tracked(source, &self.target.edit(), None)
    }

    pub(super) fn run_tracked(
        &self, source: &dyn Source, edit: &NoticeEdit, request: Option<NoticeRequest>,
    ) -> (Outcome, Snapshot) {
        if matches!(self.target, Setting::Seconds(_)) {
            let latest = Snapshot::read(source);
            if let Err(reason) = latest.check(self) {
                if let Some(request) = request {
                    request.cancel();
                }
                return (Err(Issue::Blocked(reason)), latest);
            }
        }
        let receipt = source.edit_notices_with_receipt(&self.from, edit);
        let latest = Snapshot::read(source);
        let checked = self.verify(&latest, edit);
        if let Some(request) = request {
            request.finish(receipt, checked);
        }
        let verified = matches!(receipt, NoticeReceipt::Written(Ok(())) | NoticeReceipt::Unchanged)
            && checked.is_ok();
        let result = if verified { Ok(receipt) } else { Err(Issue::Reported(receipt)) };
        (result, latest)
    }
}
