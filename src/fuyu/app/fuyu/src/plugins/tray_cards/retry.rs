use app_kernel::{Plugin, Status, SwitchSnapshot};
use app_shell_core::tray::Deed;
use fuyu_api::Point;
use gpui::{App, EntityId};

use super::Bridge;

#[derive(PartialEq)]
pub(super) struct TrayRetry {
    original: SwitchSnapshot,
    point: String,
    why: String,
}

impl TrayRetry {
    pub(super) fn new(plugin: &Plugin, point: &str, original: &SwitchSnapshot) -> Option<Self> {
        let Status::Broken { why } = &plugin.status else { return None };
        (original.id() == plugin.id.as_ref() && original.can_retry()).then(|| Self {
            original: original.clone(),
            point: point.to_owned(),
            why: why.clone(),
        })
    }

    fn current(&self, plugin: &Plugin, snapshot: &SwitchSnapshot) -> bool {
        self.original == *snapshot
            && snapshot.can_retry()
            && matches!(&plugin.status, Status::Broken { why } if why == &self.why)
            && plugin.manifest.as_ref().is_some_and(|manifest| {
                manifest.points.iter().find(|point| point.kind == Point::Tray)
                    .is_some_and(|point| point.id == self.point)
            })
    }
}

impl Bridge {
    pub(super) fn tray_retry(&self, tray: EntityId) -> impl Fn(&str, &TrayRetry, &mut App) + use<> {
        let bridge = self.me.clone();
        move |id, retry, cx| {
            let Some(bridge) = bridge.upgrade() else { return };
            if retry.original.id() != id
                || bridge.tray_card.borrow().as_ref().is_none_or(|card| card.entity_id() != tray)
            {
                return;
            }
            let Some(kernel) = bridge.kernel() else { return };
            if !kernel.plugins_with_switches().iter().any(|(plugin, snapshot)| {
                plugin.id.as_ref() == id && retry.current(plugin, snapshot)
            }) {
                return;
            }
            let Some(request) = Self::prepare_retry_switch(kernel, retry.original.clone()) else { return };
            Self::submit_retry(id.to_owned(), request, cx);
            if let Some(take) = bridge.tray_deed.borrow().as_ref() {
                take(Deed::Retry { plugin: id.to_owned() }, cx);
            }
        }
    }
}
