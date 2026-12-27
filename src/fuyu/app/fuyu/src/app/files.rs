use std::time::Instant;

use app_shell_core::{arbiter::desk::Reply, tray::IslandStep};
use app_shell_ui::Notice;
use gpui::AsyncApp;

use super::{Event, Front, handed, offer};

pub(super) enum PendingNotice {
    Handed(Vec<handed::Failed>),
    Offer(offer::Offer),
    Direct(Notice),
}

#[derive(Default)]
pub(super) struct StagedNotices(Vec<PendingNotice>);

impl StagedNotices {
    pub(super) fn stage(&mut self, shown: bool, attached: bool, item: PendingNotice) -> Option<PendingNotice> {
        if shown && !attached {
            self.0.push(item);
            None
        } else {
            Some(item)
        }
    }

    pub(super) fn drain(&mut self) -> Vec<PendingNotice> {
        std::mem::take(&mut self.0)
    }

    pub(super) fn clear(&mut self) -> bool {
        let had_handed = self.0.iter().any(|item| matches!(item, PendingNotice::Handed(_)));
        self.0.clear();
        had_handed
    }
}

impl Front {
    fn ensure_island_for_notice(&self, cx: &mut AsyncApp) {
        if !self.shown.get().is_shown() {
            self.step(IslandStep::Show { focused: false }, cx);
        }
    }

    pub(super) fn show_handed_failures(&self, failed: Vec<handed::Failed>, cx: &mut AsyncApp) {
        if !self.handed.borrow().has_choice() && failed.is_empty() {
            return;
        }
        self.ensure_island_for_notice(cx);
        let staged = self.pending_notices.borrow_mut().stage(
            self.shown.get().is_shown(),
            self.windows.attached(),
            PendingNotice::Handed(failed),
        );
        if let Some(PendingNotice::Handed(failed)) = staged {
            self.deliver_handed(failed, cx);
        }
    }

    fn deliver_handed(&self, failed: Vec<handed::Failed>, cx: &mut AsyncApp) {
        let choice = self.handed.borrow_mut().choice(self.lang.get());
        if let Some(notice) = choice {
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

    pub(super) fn present_offer(&self, offer: offer::Offer, cx: &mut AsyncApp) {
        self.ensure_island_for_notice(cx);
        let staged = self.pending_notices.borrow_mut().stage(
            self.shown.get().is_shown(),
            self.windows.attached(),
            PendingNotice::Offer(offer),
        );
        if let Some(PendingNotice::Offer(offer)) = staged {
            let now = self.engine.get().and_then(|engine| engine.version_of(&offer.id));
            self.offers.borrow_mut().present(offer, now.as_deref(), self.lang.get(), |notice| {
                offer::notify(self.island(), notice, cx)
            });
        }
    }

    pub(super) fn show_host_notice(&self, notice: Notice, cx: &mut AsyncApp) {
        self.ensure_island_for_notice(cx);
        let staged = self.pending_notices.borrow_mut().stage(
            self.shown.get().is_shown(),
            self.windows.attached(),
            PendingNotice::Direct(notice),
        );
        if let Some(PendingNotice::Direct(notice)) = staged {
            _ = offer::notify(self.island(), notice, cx);
        }
    }

    pub(super) fn flush_pending_notices(&self, cx: &mut AsyncApp) {
        let items = self.pending_notices.borrow_mut().drain();
        for item in items {
            match item {
                PendingNotice::Handed(failed) => self.deliver_handed(failed, cx),
                PendingNotice::Offer(offer) => {
                    let now = self.engine.get().and_then(|engine| engine.version_of(&offer.id));
                    self.offers.borrow_mut().present(offer, now.as_deref(), self.lang.get(), |notice| {
                        offer::notify(self.island(), notice, cx)
                    });
                }
                PendingNotice::Direct(notice) => _ = offer::notify(self.island(), notice, cx),
            }
        }
    }

    pub(super) fn drop_pending_notices(&self) {
        if self.pending_notices.borrow_mut().clear() {
            self.handed.borrow_mut().drop_unasked_choices();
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_kernel::Patience;
    use futures::channel::mpsc::unbounded;

    use super::*;
    use crate::{handed::Hander, offer::fake, words::Lang};

    #[test]
    fn detached_wakes_hold_banners_until_attached_and_drop_unasked_choices_on_failure() {
        let mut staged = StagedNotices::default();
        let notice = offer::installed("Demo", true, false, Lang::Zh);
        assert!(staged.stage(true, false, PendingNotice::Direct(notice.clone())).is_none());
        assert!(staged.stage(true, false, PendingNotice::Handed(Vec::new())).is_none());
        let drained = staged.drain();
        assert_eq!(drained.len(), 2);
        assert!(matches!(&drained[0], PendingNotice::Direct(one) if one == &notice));
        assert!(staged.stage(true, true, PendingNotice::Direct(notice)).is_some());

        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.script("take", fake::quiet);
            for id in ["@a/one", "@b/two"] {
                world.install(id, "take", r#"
                    commands = [{ id = "open", title = { zh = "开", en = "Open" }, opens_files = [".note"] }]
                "#).await;
            }
            let folder = world.package("@c/single", "1.0.0", "take", r#"
                commands = [{ id = "open", title = { zh = "开", en = "Open" }, opens_files = [".solo"] }]
            "#);
            world.kernel.install(folder, false, Patience::User).await.unwrap();
            world
        });

        let (events, _inbox) = unbounded();
        let mut hander = Hander::new(events, Instant::now());
        assert!(hander.take(Vec::new(), vec!["x.note".into(), "y.solo".into(), "z.note".into()], Some(Arc::clone(&world.kernel))).is_empty());
        assert!(hander.has_choice());
        assert!(staged.stage(true, false, PendingNotice::Handed(Vec::new())).is_none());
        assert!(staged.clear());
        assert!(hander.drop_unasked_choices());
        assert!(!hander.has_choice());
        assert!(hander.choice(Lang::Zh).is_none());
        runtime.block_on(world.kernel.close());
    }
}
