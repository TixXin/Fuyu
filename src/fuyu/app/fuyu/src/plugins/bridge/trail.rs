use std::ops::ControlFlow::{self, Break, Continue};

use app_kernel::AnswerOutcome as Intake;
use app_shell_ui::{AnswerOutcome, TrailReply, TrailTarget};
use futures::{FutureExt, future::BoxFuture};
use gpui::App;

use super::Bridge;

#[cfg(test)]
mod tests;

type TrailSubmission = ControlFlow<TrailReply, Result<BoxFuture<'static, AnswerOutcome>, AnswerOutcome>>;

fn outcome(value: Intake) -> AnswerOutcome {
    match value {
        Intake::Queued => AnswerOutcome::Queued,
        Intake::NotQueued => AnswerOutcome::NotQueued,
        Intake::Stale => AnswerOutcome::Stale,
        Intake::Unknown => AnswerOutcome::Unknown,
    }
}

impl Bridge {
    pub(crate) fn submit_trail(&self, target: &TrailTarget, _: &mut App) -> TrailSubmission {
        let Some((at, action, owner)) = self.checked_trail(target) else { return Break(TrailReply::Rejected) };
        if action.is_empty() {
            return Break(target.page().cloned().map_or(TrailReply::Rejected, TrailReply::Open));
        }
        if self.retry_failed(&at, &action) {
            return Break(TrailReply::Accepted);
        }
        let Some(kernel) = self.kernel() else { return Break(TrailReply::Rejected) };
        Continue(kernel.submit_trail(&at.plugin, &owner, at.surface, action)
            .map(|receipt| receipt.map(outcome).boxed())
            .map_err(outcome))
    }
}
