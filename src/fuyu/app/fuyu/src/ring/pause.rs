use std::sync::Arc;

use app_shell_core::arbiter::notices::Notices;
use app_shell_settings::{Desk, NoticeEdit, NoticeSave, NoticeSaveError, Source};
use app_shell_ui::{PauseOutcome, PauseReceipt, PauseReply, PauseRequest};
use futures::channel::oneshot;
use gpui::App;

#[cfg(test)]
mod tests;

pub(super) fn read(desk: &Desk) -> Option<bool> {
    let (latest, trouble) = desk.notices();
    trouble.is_none().then_some(latest.paused)
}

pub(super) fn submit(desk: Arc<Desk>, request: PauseRequest, cx: &App) -> PauseReply {
    let (send, receive) = oneshot::channel();
    let (original, wanted) = (request.original(), request.wanted());
    cx.background_executor().spawn(async move {
        let _ = send.send(save(&desk, original, wanted));
    }).detach();
    Box::pin(async move {
        let (outcome, current) = receive.await.unwrap_or((PauseOutcome::Unconfirmed, None));
        PauseReceipt { request, outcome, current }
    })
}

fn save(desk: &Desk, original: bool, wanted: bool) -> (PauseOutcome, Option<bool>) {
    let original = Notices { paused: original, ..Default::default() };
    let edit = NoticeEdit { paused: Some(wanted), ..Default::default() };
    let result = desk.edit_notices(&original, &edit);
    let current = read(desk);
    let outcome = match result {
        Err(NoticeSaveError::Conflict) => PauseOutcome::Conflict,
        Err(NoticeSaveError::InvalidData) => PauseOutcome::InvalidData,
        Err(NoticeSaveError::Unavailable) => PauseOutcome::Unavailable,
        Err(NoticeSaveError::WriteFailed) => PauseOutcome::WriteFailed,
        Ok(_) if current.is_none() => PauseOutcome::Unconfirmed,
        Ok(_) if current != Some(wanted) => PauseOutcome::Conflict,
        Ok(NoticeSave::Saved) => PauseOutcome::Saved,
        Ok(NoticeSave::Unchanged) => PauseOutcome::Unchanged,
    };
    (outcome, current)
}
