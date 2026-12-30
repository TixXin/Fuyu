use std::sync::{Arc, Weak, atomic::Ordering};

use fuyu_api::{Point, Surface};
use tokio::sync::{mpsc, oneshot};

use super::{After, Msg, Phase, Status, Told, Unit};
use crate::{Kernel, Package, PluginState, lock, shared::{Book, Shared, UnitHandle}};

#[cfg(test)]
mod tests;

pub(crate) struct Visibility {
    owner: Weak<Package>,
    channel: mpsc::WeakUnboundedSender<Msg>,
    since: u64,
    surface: Surface,
    visible: bool,
}

fn declared(package: &Package, surface: &Surface) -> bool {
    let complete = match surface.point {
        Point::Widget => surface.instance.as_deref().and_then(|id| id.strip_prefix("desktop/"))
            .is_some_and(|card| !card.is_empty()),
        Point::IslandPage => surface.instance.is_none(),
        _ => false,
    };
    complete && !surface.id.is_empty() && package.manifest.points.iter()
        .filter(|point| point.kind == surface.point && point.id == surface.id).count() == 1
}

fn target<'a>(
    shared: &Shared, book: &'a Book, plugin: &str, since: u64, surface: &Surface,
) -> Option<(&'a Arc<Package>, &'a UnitHandle)> {
    let (package, unit) = book.press_target(plugin)?;
    let entry = book.roster.plugins.get(plugin)?;
    let manifest = &package.manifest;
    if shared.closing.load(Ordering::SeqCst)
        || book.hunting.now().is_some_and(|hunt| hunt.paused.iter().any(|id| id == plugin))
        || entry.since != since || package.id.as_ref() != plugin || manifest.id != plugin
        || manifest.version != entry.version || manifest.runtime != entry.runtime
        || package.folder != shared.packages().join(&entry.folder) || !declared(package, surface)
    {
        return None;
    }
    Some((package, unit))
}

impl Kernel {
    pub fn visible_for(
        &self, plugin: &str, expected: &PluginState, surface: Surface, visible: bool,
    ) -> Option<oneshot::Receiver<Status>> {
        if !expected.saved_on() || expected.paused || expected.runtime_blocked || expected.update_pending
            || !matches!(expected.status, Some(Status::Running | Status::Idle | Status::Starting))
        {
            return None;
        }
        let book = lock(&self.0.book);
        let (package, unit) = target(&self.0, &book, plugin, expected.since, &surface)?;
        if expected.matches_manifest(&package.manifest) != Some(true)
            || expected.version.as_deref() != Some(package.manifest.version.as_str())
            || expected.runtime != package.manifest.runtime
        {
            return None;
        }
        let change = Visibility {
            owner: Arc::downgrade(package),
            channel: unit.tx.downgrade(),
            since: expected.since,
            surface,
            visible,
        };
        let (reply, receipt) = oneshot::channel();
        unit.tx.send(Msg::VisibleFor(change, reply)).ok()?;
        Some(receipt)
    }
}

impl Unit {
    pub(super) fn mark_visible(&mut self, surface: &Surface, visible: bool) -> bool {
        self.unopened &= !visible;
        if visible {
            self.visible.insert(surface.clone())
        } else {
            self.visible.remove(surface) && self.copy.is_some()
        }
    }

    pub(super) fn receive_visibility(&mut self, change: Visibility, reply: Told<Status>) {
        let shared = self.shared.clone();
        let (status, notify) = {
            let book = lock(&shared.book);
            let Some((package, unit)) = target(&shared, &book, &self.id, change.since, &change.surface) else {
                return;
            };
            if !change.owner.ptr_eq(&Arc::downgrade(package))
                || !self.package.as_ref().is_some_and(|active| Arc::ptr_eq(active, package))
                || !change.channel.upgrade().is_some_and(|tx| tx.same_channel(&self.tx))
                || !unit.tx.same_channel(&self.tx) || !Arc::ptr_eq(&unit.status, &self.status)
                || self.closing || self.rest.is_some() || self.trial.is_some()
            {
                return;
            }
            let status = lock(&unit.status);
            let ready = match (&self.phase, &*status) {
                (Phase::Idle, Status::Idle) => self.held.is_none(),
                (Phase::Launching | Phase::Starting { .. }, Status::Starting) => true,
                (Phase::Running, Status::Running) => self.open() && self.copy.is_some(),
                (Phase::Stopping { then: After::Idle | After::Afresh, .. }, Status::Running) => self.held.is_none(),
                _ => false,
            };
            if !ready || reply.is_closed() {
                return;
            }
            (status.clone(), self.mark_visible(&change.surface, change.visible))
        };
        if notify {
            self.look(change.surface, change.visible);
        }
        let _ = reply.send(status);
    }
}
