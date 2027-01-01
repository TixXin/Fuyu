mod actions;
mod rows;
#[cfg(test)]
mod edit_request;

use gpui::EntityId;

use super::*;

impl Bridge {
    pub(in crate::plugins) fn tell_settings(&self, local: &At, source: EntityId, event: Event) {
        if self.is_card_page(source) {
            drop(self.inbox.unbounded_send(Msg::Told { at: local.clone(), source, version: 0, event }));
            return;
        }
        let Some(block) = self.settings_views.local(local) else { return };
        if block.page.entity_id() != source { return; }
        let version = self.settings_version(local, &event);
        drop(self.inbox.unbounded_send(Msg::Told { at: block.at.clone(), source, version, event }));
    }

    fn is_card_page(&self, source: EntityId) -> bool {
        self.settings_views.cards.borrow().iter().any(|card| card.source == source)
    }

    fn settings_version(&self, local: &At, event: &Event) -> u64 {
        let list = match event { Event::Rows { list, .. } => list.as_str(), _ => "" };
        self.refresh.borrow().version(local, list)
    }

    pub(in crate::plugins) fn route_settings(&self, msg: Msg, cx: &mut AsyncApp) -> Option<Msg> {
        match msg {
            Msg::News(News::Changed { plugin, surface, list }) if surface.point == Point::Settings => {
                if surface.instance.is_none() {
                    cx.update(|cx| self.settings_changed(&At { plugin, surface }, list, cx));
                } else {
                    cx.update(|cx| self.card_changed(&plugin, &surface, list.as_deref(), cx));
                }
            }
            Msg::News(News::Edit { plugin, origin, surface, key, edit }) if surface.point == Point::Settings => {
                if surface.instance.is_some() {
                    cx.update(|cx| {
                        if self.kernel().is_some_and(|kernel| origin.is_current(&kernel, &plugin)) {
                            self.card_edit(&plugin, &surface, &key, edit, cx);
                        }
                    });
                    return None;
                }
                let block = self.settings_views.unique(&At { plugin, surface })?;
                let slot = block.current()?;
                if !slot.accepts_edit() { return None; }
                let _ = slot.window.update(cx, |_, window, cx| {
                    if slot.showing(block.request.get(), cx) && origin.is_current(slot.kernel(), &slot.plugin) {
                        block.page.update(cx, |page, cx| page.edit(&key, edit, window, cx));
                    }
                });
            }
            Msg::News(News::Status { ref plugin, ref status }) => {
                cx.update(|cx| {
                    self.settings_status(plugin, status, cx);
                    self.card_status(plugin, status, cx);
                });
                return Some(msg);
            }
            Msg::News(News::Plugins) => {
                cx.update(|cx| {
                    if let Some(host) = self.settings_views.host() { host.prune(cx); }
                    self.release_inactive(cx);
                    self.check_card_pages(cx);
                });
                return Some(msg);
            }
            Msg::Told { source, event, .. } | Msg::Pressed { source, event, .. } if self.is_card_page(source) => {
                cx.update(|cx| self.card_told(source, event, cx));
            }
            Msg::Told { at, source, version, event } if at.surface.point == Point::Settings => {
                let block = self.settings_views.at(&at).into_iter().find(|block| block.page.entity_id() == source)?;
                if self.settings_version(&block.local, &event) != version { return None; }
                let slot = block.current()?;
                cx.update(|cx| match event {
                    Event::Rows { list, from, to } => {
                        self.settings_rows(&block, &slot, Range { source, version, list, from, to }, cx);
                    }
                    Event::Act(act) => self.settings_action(&slot, act, String::new()),
                    Event::Press { act, seal } => self.settings_action(&slot, act, seal),
                    Event::Drive { channel: writer, value, final_value } => self.drive(&block.local, writer, value, final_value, cx),
                    Event::Link(url) if ["https://", "http://", "mailto:"].iter().any(|start| url.starts_with(start)) => cx.open_url(&url),
                    Event::Link(_) => log::warn!("plugins: {} linked to an address that is not opened", at.plugin),
                });
            }
            other => return Some(other),
        }
        None
    }

    pub(in crate::plugins) fn without_island(&self, msg: Msg, cx: &mut App) {
        match msg {
            Msg::Ready(kernel) => {
                self.readings_ready(&kernel, cx);
                *self.kernel.borrow_mut() = Some(kernel);
            }
            Msg::Stores { blobs, data } => {
                pictures::lend(blobs);
                *self.data.borrow_mut() = Some(data);
            }
            Msg::Level(level) => self.level(level, cx),
            Msg::News(News::Live { plugin, origin, name, seq, value }) => self.live_reading(plugin, origin, name, seq, value, cx),
            Msg::News(News::Status { plugin, status: Status::Running }) => self.expire_readings(&plugin, cx),
            Msg::News(News::Status { plugin, .. }) => {
                self.stop_live(&plugin, cx);
                self.svgs.forget(&plugin);
            }
            _ => {}
        }
    }

    fn settings_status(&self, plugin: &str, status: &Status, cx: &mut App) {
        let Some(host) = self.settings_views.host() else { return };
        if matches!(status, Status::Running) {
            let blocks: Vec<_> = self.settings_views.blocks.borrow().values().filter_map(Weak::upgrade)
                .filter(|block| &*block.at.plugin == plugin && block.active()).collect();
            for block in blocks { self.bind(&block.local, &block.page, cx); }
        } else if !matches!(status, Status::Idle | Status::Starting) {
            host.forget(plugin, cx);
            self.release_inactive(cx);
        }
    }

    fn settings_changed(&self, at: &At, list: Option<String>, cx: &mut App) {
        let Some(list) = list else {
            if let Some(host) = self.settings_views.host() { host.changed(&at.plugin, &at.surface, cx); }
            return;
        };
        for block in self.settings_views.at(at) {
            let page = block.page.read(cx);
            if page.list(&list).is_none() && page.grid(&list).is_none() { continue; }
            block.cancel_rows(&list, None);
            self.refresh.borrow_mut().change(&block.local, Some(&list));
            self.pictures.invalidate(&block.local, cx);
            block.page.update(cx, |page, cx| page.rows_changed(&list, cx));
        }
    }
}
