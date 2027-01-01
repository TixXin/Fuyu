use std::sync::{Arc, Weak, atomic::Ordering};

use tokio::{sync::mpsc::WeakUnboundedSender, time::timeout};

use super::{Hunt, resume::safe_paused};
use crate::{
    Package, Status, Why,
    install::Gate,
    lock,
    roster::Entry,
    shared::{Book, Shared, UnitHandle},
    unit::Msg,
};

pub(super) const CHANGED: &str =
    "无法确认参与排查的插件及启停状态，请重新排查 / Could not verify the plugins and their state. Restart the search.";

#[derive(Clone)]
pub(super) struct Identity {
    package: Weak<Package>,
    pub(super) gate: Weak<Gate>,
    pub(super) tx: WeakUnboundedSender<Msg>,
}

impl Identity {
    pub(super) fn capture(package: &Arc<Package>, unit: &UnitHandle) -> Self {
        Self {
            package: Arc::downgrade(package),
            gate: Arc::downgrade(&unit.gate),
            tx: unit.tx.downgrade(),
        }
    }

    pub(super) fn matches(&self, shared: &Shared, book: &Book, id: &str, entry: &Entry) -> bool {
        book.packages.get(id).is_some_and(|package| {
            self.package.ptr_eq(&Arc::downgrade(package))
                && &*package.id == id
                && package.manifest.id == id
                && package.manifest.runtime == entry.runtime
                && package.manifest.version == entry.version
                && package.folder == shared.packages().join(&entry.folder)
        }) && book.units.get(id).is_some_and(|unit| {
            self.gate.ptr_eq(&Arc::downgrade(&unit.gate))
                && self.tx.upgrade().is_some_and(|tx| tx.same_channel(&unit.tx))
        })
    }
}

pub(super) struct Owner {
    entry: Entry,
    live: Option<Identity>,
}

impl Owner {
    pub(super) fn saved(mut entry: Entry) -> Self {
        entry.updating = None;
        Self { entry, live: None }
    }

    pub(super) fn gate(&self) -> Option<Arc<Gate>> {
        self.live.as_ref()?.gate.upgrade()
    }

    pub(super) fn current(&self, shared: &Shared, book: &Book, id: &str) -> bool {
        self.entry.off.is_none()
            && book.roster.plugins.get(id) == Some(&self.entry)
            && match &self.live {
                Some(live) => live.matches(shared, book, id, &self.entry),
                None => !book.units.contains_key(id) && !book.packages.contains_key(id),
            }
    }
}

impl Book {
    pub(super) fn start_hunt(&mut self, hunt: &Hunt) -> Result<(), String> {
        self.hunting.set(Some(hunt.clone()))?;
        self.hunting.owners = hunt.suspects.iter()
            .map(|id| (id.clone(), Owner::saved(self.roster.plugins[id].clone())))
            .collect();
        self.bind_hunt();
        Ok(())
    }

    pub(super) fn bind_hunt(&mut self) {
        for (id, owner) in &mut self.hunting.owners {
            if owner.live.is_none()
                && let Some(package) = self.packages.get(id.as_str())
                && let Some(unit) = self.units.get(id.as_str())
            {
                owner.live = Some(Identity::capture(package, unit));
            }
        }
    }

    pub(super) fn invalidate_hunt(&mut self, id: &str) {
        if self.hunting.owners.contains_key(id) {
            self.hunting.owners.clear();
        }
    }

    pub(super) fn hunt_current(&self, shared: &Shared) -> bool {
        !shared.closing.load(Ordering::SeqCst)
            && !self.hunting.owners.is_empty()
            && self.hunting.owners.iter().all(|(id, owner)| owner.current(shared, self, id))
    }

    fn can_blame(&self, shared: &Shared, hunt: &Hunt) -> bool {
        let which = *lock(&shared.started);
        self.hunt_current(shared) && hunt.suspects.iter().all(|id| {
            let paused = hunt.paused.contains(id);
            !self.roster.missing_runtime.contains(id)
                && self.roster.plugins.get(id).is_some_and(|entry| !safe_paused(which, entry))
                && self.roster.paused.contains(id) == paused
                && self.units.get(id.as_str()).is_some_and(|unit| {
                    !unit.tx.is_closed() && match &*lock(&unit.status) {
                        Status::Off { why: Some(Why::Paused) } => paused,
                        Status::Off { .. } | Status::Broken { .. } | Status::Updating => false,
                        _ => !paused,
                    }
                })
        })
    }
}

impl Shared {
    pub(super) async fn hunt_gate<'a>(
        &self, id: &str, gate: &'a Gate,
    ) -> Result<tokio::sync::MutexGuard<'a, ()>, String> {
        let wait = self.limits.update_wait + self.limits.start + self.limits.ask;
        timeout(wait, gate.serial.lock()).await
            .map_err(|_| format!("{id} 仍在忙，请重试 / {id} is still busy, try again"))
    }

    pub(super) async fn stop_found(&self, id: &Arc<str>) -> Result<Option<Identity>, String> {
        let live = lock(&self.book).hunting.owners.get(&**id).and_then(|owner| owner.live.clone());
        let Some(live) = live else { return Ok(None) };
        let Some(gate) = live.gate.upgrade() else { return Ok(None) };
        let _current = self.hunt_gate(id, &gate).await?;
        let detail = "it was found while searching for the plugin that makes trouble".into();
        let stopped = self.turn_off_if_locked(id, Why::Faults { detail }, |book| {
            book.hunting.now().is_some_and(|hunt| book.can_blame(self, hunt))
        }).await?;
        Ok(stopped.then_some(live))
    }

    pub(super) fn still_found(&self, id: &str, live: &Identity) -> bool {
        let book = lock(&self.book);
        book.roster.plugins.get(id).is_some_and(|entry| {
            matches!(entry.off, Some(Why::Faults { .. })) && live.matches(self, &book, id, entry)
        })
    }
}
