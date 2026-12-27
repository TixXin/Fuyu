use std::time::Duration;

use app_shell_core::tray::IslandNow;
use app_shell_settings::{TROUBLE, Target};
use app_shell_ui::Island;
use gpui::{AsyncApp, WindowHandle};

use super::{Front, moments::look_above};
use crate::beside;

impl Front {
    pub(super) fn island(&self) -> WindowHandle<Island> {
        self.windows.route.handle()
    }

    pub(super) async fn sync_island(&self, cx: &mut AsyncApp) {
        let state = self.shown.get();
        if state == IslandNow::Off {
            self.drop_pending_notices();
            self.windows.detach(cx);
        } else if state.is_shown() && !self.windows.attached() {
            match self.windows.attach(cx).await {
                Ok(()) => self.flush_pending_notices(cx),
                Err(error) => {
                    self.drop_pending_notices();
                    log::warn!(target: "app_island_visibility", "panel unavailable");
                    log::error!("cannot show the island: {error}");
                    self.turn_to(if self.off.get() { IslandNow::Off } else { IslandNow::Hidden }, cx);
                    cx.update(|cx| self.settings.show(Target::Page(TROUBLE), cx));
                }
            }
        }
    }

    pub(super) fn after_fold(&self, cx: &mut AsyncApp) {
        if self.off.get() && self.shown.get().is_shown()
            && self.island().update(cx, |island, _, _| island.visit_ended()).unwrap_or(false)
        {
            self.turn_to(IslandNow::Off, cx);
        }
    }

    pub(super) fn watch_island(&self, cx: &mut AsyncApp) {
        let (route, begun) = (self.windows.route.clone(), self.begun);
        let (covers, wings, queued) = (self.slips.clone(), self.plugins.clone(), self.queued.clone());
        let records = self.tastes.demotions();
        let mut saved = records.read().unwrap_or_default();
        cx.spawn(async move |cx| {
            let mut wait = Duration::from_millis(800);
            loop {
                cx.background_executor().timer(wait).await;
                let island = route.handle();
                if look_above(island, begun, cx).is_err() {
                    continue;
                }
                beside::look(&wings, island, begun, cx);
                if let Ok((quiet, interval, demotions)) = island.update(cx, |island, _, _| {
                    (island.desk().is_quiet(), island.poll_interval(), island.desk().demotions())
                }) {
                    if demotions != saved {
                        records.note(demotions.clone());
                        saved = demotions;
                        let pending = records.clone();
                        cx.background_executor().spawn(async move { pending.save() }).detach();
                    }
                    wait = interval;
                    if quiet {
                        queued.hush_all(&covers);
                    }
                    covers.look(quiet, std::time::Instant::now());
                }
            }
        }).detach();
    }
}

pub(super) fn sizes(kept: app_kernel::Preferences, cx: &AsyncApp) -> futures::channel::mpsc::UnboundedSender<app_shell_ui::SizeChange> {
    use app_shell_ui::SizeChange;
    use futures::StreamExt;
    use serde_json::json;

    let (send, mut changes) = futures::channel::mpsc::unbounded();
    cx.background_executor().spawn(async move {
        while let Some(change) = changes.next().await {
            let result = kept.edit(|all| {
                let island = all.entry(crate::tastes::ISLAND).or_insert_with(|| json!({}));
                let fields = island.as_object_mut().ok_or("invalid island settings")?;
                match change {
                    SizeChange::Page(key, size) => {
                        let pages = fields.entry("page_sizes").or_insert_with(|| json!({}));
                        let pages = pages.as_object_mut().ok_or("invalid page sizes")?;
                        pages.insert(key, json!(size));
                    }
                    SizeChange::Panel(size) => {
                        fields.insert("panel".to_owned(), json!(size));
                    }
                    SizeChange::Bar(width) => {
                        fields.insert("bar_mode".to_owned(), json!("fixed"));
                        fields.insert("bar_fixed_width".to_owned(), json!(width));
                    }
                    SizeChange::BarFits => {
                        fields.insert("bar_mode".to_owned(), json!("auto"));
                    }
                    SizeChange::BarItems(items) => {
                        let stored = fields.get("bar_items").and_then(|stored| stored.as_array()).cloned().unwrap_or_default();
                        let kept = items.iter().map(|item| {
                            let mut one = json!(item);
                            let before = stored.iter().find(|before| before["id"] == item.id.as_str()).and_then(|before| before.as_object());
                            for (key, value) in before.into_iter().flatten() {
                                if one.get(key).is_none() {
                                    one[key] = value.clone();
                                }
                            }
                            one
                        });
                        let kept: Vec<_> = kept.collect();
                        fields.insert("bar_items".to_owned(), json!(kept));
                    }
                }
                Ok(())
            });
            if let Err(error) = result {
                log::warn!("island size was not saved: {error}");
            }
        }
    }).detach();
    send
}
