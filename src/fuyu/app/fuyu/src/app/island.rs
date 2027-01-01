use std::time::Duration;

use app_kernel::Preferences;
use app_shell_core::tray::IslandNow;
use app_shell_settings::{BarItemsSave, Desk, TROUBLE, Target};
use app_shell_ui::{Island, SizeChange};
use futures::{StreamExt, channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded}};
use gpui::{AsyncApp, WindowHandle};
use serde_json::{Map, Value, json};

use super::{Event, Front, moments::look_above};
use crate::beside;

mod bar_visibility;
mod bar_width;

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
                    cx.update(|cx| self.settings.show_without_island(Target::Page(TROUBLE), cx));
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

pub(super) fn sizes(kept: Preferences, events: UnboundedSender<Event>, cx: &AsyncApp) -> UnboundedSender<SizeChange> {
    let (send, changes) = unbounded();
    let worker = save_sizes(kept, events, changes, |result| match result {
        Ok(BarItemsSave::Saved | BarItemsSave::Unchanged) => {}
        Ok(BarItemsSave::Conflict) => log::warn!("bar items changed before the menu choice was saved"),
        Err(_) => log::warn!("bar item visibility was not saved"),
    });
    cx.background_executor().spawn(worker).detach();
    send
}

async fn save_sizes(
    kept: Preferences,
    events: UnboundedSender<Event>,
    mut changes: UnboundedReceiver<SizeChange>,
    mut report: impl FnMut(Result<BarItemsSave, String>),
) {
    let desk = Desk::new(kept.clone());
    while let Some(change) = changes.next().await {
        let result = match change {
            SizeChange::BarWidth { mode, fixed, extra, percent, target } => {
                let original = bar_width::Width { mode, fixed, extra, percent };
                bar_width::save(&kept, &events, Some(original), target)
            }
            SizeChange::Bar(width) => bar_width::save(&kept, &events, None, Some(width)),
            SizeChange::BarFits => bar_width::save(&kept, &events, None, None),
            SizeChange::BarVisibility { id, original, offered, proposed } => {
                report(bar_visibility::save(&desk, &events, &id, &original, &offered, &proposed));
                continue;
            }
            SizeChange::BarItems(items) => edit(&kept, |fields| bar_visibility::legacy(fields, &items)),
            SizeChange::Page(key, size) => edit(&kept, |fields| {
                let pages = fields.entry("page_sizes").or_insert_with(|| json!({}));
                let pages = pages.as_object_mut().ok_or("invalid page sizes")?;
                pages.insert(key, json!(size));
                Ok(())
            }),
            SizeChange::Panel(size) => edit(&kept, |fields| {
                fields.insert("panel".to_owned(), json!(size));
                Ok(())
            }),
        };
        if let Err(error) = result {
            log::warn!("island size was not saved: {error}");
        }
    }
}

fn edit(
    kept: &Preferences,
    update: impl FnOnce(&mut Map<String, Value>) -> Result<(), String>,
) -> Result<(), String> {
    kept.edit(|all| {
        let island = all.entry(crate::tastes::ISLAND).or_insert_with(|| json!({}));
        update(island.as_object_mut().ok_or("invalid island settings")?)
    })
}
