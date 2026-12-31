use std::sync::Arc;

use app_shell_core::arbiter::notices::Mode;

use super::{NoticeValue, SaveId, SaveIssue, SaveIssues, SaveOutcome, SaveRequest, SaveSnapshot, SaveTarget, SaveWindow};
use crate::{NoticeEdit, NoticeReceipt, NoticeSaveError, NoticeSeconds, NoticeSnapshot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeAction {
    Change,
    Undo,
    RetryChange,
    RetryUndo,
    ConfirmChange,
    ConfirmUndo,
}

impl NoticeAction {
    pub fn is_undo(self) -> bool {
        matches!(self, Self::Undo | Self::RetryUndo | Self::ConfirmUndo)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeChange {
    Paused { original: NoticeValue<bool>, proposed: bool },
    Mode { original: NoticeValue<Mode>, proposed: Mode },
    Seconds { original: NoticeSeconds, proposed: u8, mode: NoticeValue<Mode> },
}

impl NoticeChange {
    fn from_edit(original: &NoticeSnapshot, edit: &NoticeEdit) -> Option<Self> {
        let NoticeEdit {
            paused, mode, panel_seconds, quiet_button: None, pulse: None, waits: None, missed: None,
            merges: None, brief: None, tide: None, edge: None, sources, switches, order: None,
        } = edit else { return None };
        if !sources.is_empty() || !switches.is_empty() {
            return None;
        }
        match (*paused, *mode, *panel_seconds) {
            (Some(proposed), None, None) => Some(Self::Paused { original: original.paused(), proposed }),
            (None, Some(proposed), None) => Some(Self::Mode { original: original.mode(), proposed }),
            (None, None, Some(proposed @ 3..=10)) => Some(Self::Seconds {
                original: original.panel_seconds(),
                proposed,
                mode: original.mode(),
            }),
            _ => None,
        }
    }

    pub fn matches_original(self, latest: &NoticeSnapshot) -> bool {
        fn same<T: Eq>(before: NoticeValue<T>, now: NoticeValue<T>) -> bool {
            matches!(before, NoticeValue::Stored(_) | NoticeValue::Defaulted(_)) && before == now
        }

        match self {
            Self::Paused { original, .. } => same(original, latest.paused()),
            Self::Mode { original, .. } => same(original, latest.mode()),
            Self::Seconds { original, mode, .. } => {
                matches!(original, NoticeSeconds::Stored(_) | NoticeSeconds::Defaulted(_))
                    && original == latest.panel_seconds() && same(mode, latest.mode())
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeCompletion {
    Checked { receipt: NoticeReceipt, latest: Result<(), NoticeSaveError> },
    Cancelled,
    Abandoned,
}

impl NoticeCompletion {
    fn outcome(self) -> SaveOutcome {
        match self {
            Self::Cancelled => SaveOutcome::Cancelled,
            Self::Abandoned | Self::Checked { receipt: NoticeReceipt::Unknown(_), .. } => SaveOutcome::Unknown,
            Self::Checked { receipt: NoticeReceipt::Rejected(_), .. } => SaveOutcome::NotWritten,
            Self::Checked {
                receipt: NoticeReceipt::Written(Ok(())) | NoticeReceipt::Unchanged,
                latest: Ok(()),
            } => SaveOutcome::Saved,
            Self::Checked { .. } => SaveOutcome::NeedsCheck,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoticeRecord {
    pub action: NoticeAction,
    pub change: NoticeChange,
    pub completion: Option<NoticeCompletion>,
}

impl SaveId {
    pub fn notice_completion(&self) -> Option<NoticeCompletion> {
        self.0.completion.get()?.notice
    }
}

impl SaveIssue {
    pub fn notice(&self) -> Option<NoticeRecord> {
        let (action, change) = self.id.0.notice?;
        let completion = self.outcome.and_then(|_| self.id.notice_completion());
        Some(NoticeRecord { action, change, completion })
    }
}

impl SaveIssues {
    pub fn notice_shown(&self, shown: &Arc<SaveSnapshot>, id: &SaveId) -> Option<NoticeRecord> {
        let state = self.0.lock_shown(shown)?;
        state.view.snapshot.entries.iter().find(|entry| &entry.id == id)?.notice()
    }
}

impl SaveWindow {
    pub fn begin_notice(
        &self,
        original: &NoticeSnapshot,
        edit: &NoticeEdit,
        action: NoticeAction,
    ) -> Option<NoticeRequest> {
        let change = NoticeChange::from_edit(original, edit)?;
        let target = SaveTarget::notice(change);
        let request = self.begin_locked(self.issues.0.lock(), target, Some((action, change)));
        Some(NoticeRequest(request))
    }
}

#[must_use]
pub struct NoticeRequest(SaveRequest);

impl NoticeRequest {
    pub fn id(&self) -> SaveId {
        self.0.id()
    }

    pub fn finish(self, receipt: NoticeReceipt, latest: Result<(), NoticeSaveError>) {
        self.complete(NoticeCompletion::Checked { receipt, latest });
    }

    pub fn cancel(self) {
        self.complete(NoticeCompletion::Cancelled);
    }

    fn complete(mut self, completion: NoticeCompletion) {
        self.0.complete(completion.outcome(), Some(completion));
    }
}
