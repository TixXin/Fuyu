use std::time::Instant;

use app_shell_core::{arbiter::desk::Reply, tray::IslandStep};
use gpui::AsyncApp;

use super::{Event, Front, handed};

impl Front {
    pub(super) fn show_handed_failures(&self, failed: Vec<handed::Failed>, cx: &mut AsyncApp) {
        let choice = self.handed.borrow_mut().choice(self.lang.get());
        if let Some(notice) = choice {
            if self.island.update(cx, |island, _, _| island.is_hidden()).unwrap_or(false) {
                self.step(IslandStep::Show { focused: false }, cx);
            }
            let result = self.island.update(cx, |island, window, cx| island.notify_user(notice, window, cx));
            if !matches!(result, Ok(Reply::Shown | Reply::Queued { .. })) {
                self.handed.borrow_mut().cancel_choice();
                drop(self.events.unbounded_send(Event::HandedTick));
            }
        }
        for notice in handed::notices(&failed, self.lang.get()) {
            drop(self.island.update(cx, |island, window, cx| {
                let _ = island.notify_user(notice, window, cx);
            }));
        }
    }

    pub(super) fn arm_handed_timer(&self, cx: &mut AsyncApp) {
        let Some(deadline) = self.handed.borrow().next_deadline() else {
            self.handed_armed.set(None);
            return;
        };
        if self.handed_armed.get().is_some_and(|armed| armed <= deadline) {
            return;
        }
        self.handed_armed.set(Some(deadline));
        let wait = deadline.saturating_duration_since(Instant::now());
        let events = self.events.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(wait).await;
            drop(events.unbounded_send(Event::HandedTick));
        })
        .detach();
    }
}
