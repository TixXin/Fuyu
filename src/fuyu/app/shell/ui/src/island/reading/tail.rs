use app_shell_core::open::reading::Reading;
use gpui::Context;

use super::Island;
use crate::BannerReading;

#[derive(Default)]
pub(super) struct Tail {
    state: Option<BannerReading>,
    connected: bool,
}

impl Tail {
    pub(super) fn next_card(&self) -> Self {
        Self { state: None, connected: self.connected }
    }

    pub(super) fn ready(&self) -> bool {
        self.state.is_some_and(BannerReading::ready)
    }
}

impl Island {
    pub fn banner_reading_changed(
        &mut self,
        plugin: &str,
        id: &str,
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        if self.picture.is_none() && self.desk.banners().shown().is_some_and(|card| {
            card.has_view && card.is(plugin, id) && card.revision == revision && self.shown.is_card(card)
        }) {
            self.sync_reading(cx);
            cx.notify();
        }
    }

    pub(super) fn report_reading(&self, read: bool, cx: &mut Context<Self>) {
        let Some(card) = &self.shown.of else { return };
        let (plugin, id) = (&card.plugin, &card.id);
        if let Some(generation) = self.shown.tail.state.and_then(BannerReading::generation) {
            self.host.banner_read_for(plugin, id, card.revision, generation, read, cx);
        } else if (!card.has_view || self.shown.tail.state == Some(BannerReading::Legacy))
            && (read || self.desk.banners().banner(plugin, id)
                .is_some_and(|current| current.has_view == card.has_view))
        {
            self.host.banner_read(plugin, id, read, cx);
        }
    }

    pub(super) fn reading_current(&mut self, cx: &mut Context<Self>) -> bool {
        let serial = self.shown.scroll.serial;
        let before = self.shown.tail.state;
        self.sync_reading(cx);
        if before != self.shown.tail.state {
            cx.notify();
        }
        serial == self.shown.scroll.serial
    }

    pub(super) fn sync_reading(&mut self, cx: &mut Context<Self>) {
        let Some(card) = self.desk.banners().shown() else { return };
        if self.picture.is_some() || !card.has_view || !self.shown.is_card(card) {
            return;
        }
        let state = self.host.banner_reading(&card.plugin, &card.id, card.revision, cx);
        let state = match state {
            BannerReading::Legacy if self.shown.tail.connected => BannerReading::Unknown,
            state => state,
        };
        let previous = self.shown.tail.state;
        if previous == Some(state) {
            return;
        }
        let completed = matches!(
            (previous, state),
            (Some(BannerReading::Waiting(a)), BannerReading::SeenAll(b)) if a == b
        );
        if previous.is_some() && !completed {
            if self.shown.is_read() {
                self.report_reading(false, cx);
            }
            let shown = &mut self.shown;
            shown.reading = Reading::default();
            shown.scroll.read_at = None;
            shown.read_at = None;
            shown.scroll.serial = shown.scroll.serial.wrapping_add(1);
            shown.asking = None;
            shown.asked_at = None;
            shown.forget = None;
            shown.unlock = None;
            self.publish_targets(cx);
        }
        self.shown.tail.connected |= state != BannerReading::Legacy;
        self.shown.tail.state = Some(state);
    }
}
