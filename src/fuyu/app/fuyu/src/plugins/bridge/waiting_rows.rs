use std::{
    collections::HashSet,
    sync::{Arc, Weak, atomic::{AtomicU64, Ordering}},
};

use app_kernel::{Kernel, News, PluginRecord, Status};
use fuyu_api::Point;
use gpui::{App, EntityId};

use super::{At, Bridge, Msg};

#[derive(Clone, Default)]
pub(super) struct Clock(Arc<AtomicU64>);

impl Clock {
    pub(super) fn message(&self, news: News) -> Msg {
        match news {
            News::Changed { plugin, surface, list: Some(list) } if surface.point == Point::Banner => {
                Msg::BannerRows { at: At { plugin, surface }, list, through: self.0.load(Ordering::Acquire) }
            }
            other => Msg::News(other),
        }
    }
}

pub(in crate::plugins) struct BannerRows {
    kernel: Weak<Kernel>,
    source: EntityId,
    installed: u64,
    stale: HashSet<EntityId>,
}

impl Bridge {
    pub(in crate::plugins) fn track_banner_rows(&self, kernel: &Arc<Kernel>, at: &At, revision: u64, cx: &App) {
        if self.recovery.closed() || !self.refresh.borrow().has_installed_tree(at) {
            return;
        }
        let Some(view) = self.element(at) else { return };
        if view.read(cx).list_ends().is_none_or(|ends| ends.is_empty()) {
            return;
        }
        if let Some(card) = self.drawn.borrow_mut().get_mut(at).filter(|card| card.revision == revision) {
            card.rows = Some(BannerRows {
                kernel: Arc::downgrade(kernel),
                source: view.entity_id(),
                installed: self.banner_clock.0.fetch_add(1, Ordering::Release) + 1,
                stale: HashSet::new(),
            });
        }
    }

    pub(in crate::plugins) fn forget_banner_rows(&self) {
        for card in self.drawn.borrow_mut().values_mut() {
            card.rows = None;
        }
    }

    pub(in crate::plugins) fn prune_banner_rows(&self) {
        let Some(kernel) = self.kernel() else { return };
        let mut drawn = self.drawn.borrow_mut();
        let mut states = None;
        for (at, card) in drawn.iter_mut() {
            if card.rows.is_none() { continue; }
            let states = states.get_or_insert_with(|| kernel.plugin_states());
            match states.get(&*at.plugin) {
                Some(PluginRecord::Installed(owner)) if owner.update_pending
                    || kernel.banner_rows_match(&at.plugin, &at.surface, card.revision, owner) => {}
                _ => card.rows = None,
            }
        }
    }

    pub(in crate::plugins) fn change_banner_rows(&self, at: &At, list: &str, through: u64, cx: &mut App) {
        if self.recovery.closed() || self.pending_banners.borrow().contains_key(at) || self.failed.borrow().contains(at) {
            return;
        }
        let Some(view) = self.element(at) else { return };
        let Some(kernel) = self.kernel() else { return };
        let mut drawn = self.drawn.borrow_mut();
        let Some(card) = drawn.get_mut(at) else { return };
        let Some(rows) = &mut card.rows else { return };
        if rows.installed > through || rows.source != view.entity_id() || !rows.kernel.ptr_eq(&Arc::downgrade(&kernel))
            || self.refresh.borrow().row_version(at, rows.source, list).is_none()
        {
            return;
        }
        let page = view.read(cx);
        let id = page.list(list).map(|list| list.entity_id()).or_else(|| page.grid(list).map(|grid| grid.entity_id()));
        let Some(id) = id.filter(|id| !rows.stale.contains(id)) else { return };
        let Some(PluginRecord::Installed(owner)) = kernel.plugin_states().remove(&*at.plugin) else { return };
        if !owner.saved_on() || owner.paused || owner.runtime_blocked || owner.update_pending
            || !matches!(owner.status, Some(Status::Running | Status::Starting | Status::Idle))
        {
            return;
        }
        if !kernel.banner_rows_match(&at.plugin, &at.surface, card.revision, &owner) {
            card.rows = None;
            return;
        }
        if !self.active(at) {
            rows.stale.insert(id);
        }
        drop(drawn);
        self.invalidate_rows(at, &view, list, cx);
    }

    pub(super) fn show_banner(&self, visible: Option<(&str, &str)>, cx: &mut App) {
        if self.recovery.closed() {
            self.forget_banner_rows();
        }
        let at = visible.map(|(plugin, id)| At::new(plugin, Point::Banner, id));
        if *self.banner_visible.borrow() == at {
            return;
        }
        if let Some(before) = self.banner_visible.replace(at.clone()) {
            self.unbind(&before, cx);
        }
        if let Some(at) = at && let Some(view) = self.element(&at) {
            if let Some(rows) = self.drawn.borrow_mut().get_mut(&at).and_then(|card| card.rows.as_mut()) {
                rows.stale.clear();
            }
            self.bind(&at, &view, cx);
        }
    }
}
