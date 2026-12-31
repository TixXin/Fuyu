use gpui::{Context, Window};

use super::{Island, now};

impl Island {
    pub(super) fn schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dwell = self
            .dwells_since
            .map(|since| since + app_shell_core::open::focus::DWELL_MS);
        let now_ms = now(cx);
        let due = [
            self.session.due_at(),
            self.visit.due_at(),
            self.desk.due_at(),
            self.reminders.panel_due(),
            self.lights.due_at(),
            self.closed.due_at(),
            self.waiting.due_at(),
            self.tags.due_at(),
            self.drops.due_at(),
            self.jelly.due_at(),
            self.ripple.due_at(),
            self.pointed.due_at(),
            self.tide_due_at(now_ms),
            self.retry.due_at(),
            self.away.tuck.due_at(),
            self.away.idle.due_at(),
            self.dim.due_at(now(cx)),
            self.peek_due_at(now_ms),
            dwell,
        ]
        .into_iter()
        .flatten()
        .min_by(f64::total_cmp);
        self.wake = due.map(|due| {
            let wait = std::time::Duration::from_secs_f64((due - now_ms).max(0.0) / 1000.0);
            cx.spawn_in(window, async move |island, cx| {
                cx.background_executor().timer(wait).await;
                drop(island.update_in(cx, Self::tick));
            })
        });
    }
}
