use std::sync::Arc;

use gpui::{AppContext, Context, SharedString, Window};

use super::{Attempt, Change, FreshSettings, NoticeSave, NoticeSaveError, Snapshot, pages};
use crate::fresh::try_update::TryUpdate;

impl FreshSettings {
    pub(super) fn check_selection(
        &mut self, key: SharedString, change: Change,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        self.changes += 1;
        let request = self.changes;
        let source = Arc::clone(&self.source);
        let writing = self.writing.clone();
        let before = self.known.notices.raw.clone();
        let focus = window.focused(cx);
        self.notices.checking.insert(key.clone(), request);
        cx.spawn_in(window, async move |this, cx| {
            writing.await;
            let latest = cx.background_spawn(async move { Snapshot::read(source.as_ref()) }).await;
            this.try_update_in(cx, |this, window, cx| {
                if this.notices.checking.get(&key) != Some(&request) {
                    return;
                }
                this.notices.checking.remove(&key);
                if let (Some(before), Some(current)) = (&before, &this.known.notices.raw)
                    && Arc::ptr_eq(before, current)
                {
                    this.known.notices = latest;
                }
                let current = &this.known.notices;
                let result = if current.check(&change).is_ok() && change.target.matches(&current.values) {
                    Ok(NoticeSave::Unchanged)
                } else {
                    Err(NoticeSaveError::Conflict)
                };
                if this.changes == request || result.is_err() {
                    let attempt = Attempt { change, result: None, confirmed: false };
                    this.notices.attempts.insert(key.clone(), attempt);
                    this.notices.received(&key, result, current);
                } else {
                    this.notices.reconcile(current);
                }
                if pages::is_notices(&this.at) {
                    if this.changes == request && focus == window.focused(cx) {
                        this.show_notice(&key, window, cx);
                    } else {
                        this.fill(window, cx);
                    }
                }
                this.panels.look_again(cx);
            });
        }).detach();
    }
}
