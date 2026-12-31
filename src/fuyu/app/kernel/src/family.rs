use std::sync::Arc;

use fuyu_api::Manifest;

use crate::{
    kernel::Kernel, ledger::Undo, lock, news::News, roster::Why,
    shared::{Book, Shared},
    unit::{Msg, Status},
};

impl Book {
    pub fn has_head(&self, manifest: &Manifest) -> bool {
        manifest.part_of().is_none_or(|head| self.packages.contains_key(head) && self.roster.enabled(head))
    }
}

impl Shared {
    fn parts_to_move(&self) -> Vec<Arc<str>> {
        let book = lock(&self.book);
        let parts = book.packages.iter().filter(|(id, package)| package.manifest.part_of().is_some() && book.roster.enabled(id));
        parts
            .filter(|(id, package)| {
                let Some(unit) = book.units.get(*id) else { return false };
                let waits = matches!(*lock(&unit.status), Status::NotNeeded);
                waits == book.has_head(&package.manifest)
            })
            .map(|(id, _)| Arc::clone(id))
            .collect()
    }

    fn undo_with(&self, head: &str) -> Undo {
        let book = lock(&self.book);
        match book.roster.plugins.get(head) {
            Some(entry) => Undo::after(entry.off.as_ref()),
            None => Undo::Everything,
        }
    }

    async fn move_part(&self, id: &Arc<str>) {
        let Some(unit) = self.unit(id) else { return };
        let _one_at_a_time = unit.gate.lock_owned().await;
        if !self.same_unit(id, &unit) || !self.parts_to_move().contains(id) {
            return;
        }
        let Some(package) = lock(&self.book).packages.get(id).cloned() else { return };
        if lock(&self.book).has_head(&package.manifest) {
            if self.is_needed(&package) {
                self.wake(id);
            }
            return;
        }
        if matches!(*lock(&unit.status), Status::Broken { .. } | Status::Updating) {
            return;
        }
        let undo = self.undo_with(package.manifest.part_of().unwrap_or_default());
        let stopped = self.ask_unit(id, |done| Msg::Off { why: None::<Why>, done }).await;
        self.put_back(Some(id), undo).await;
        if matches!(stopped, Ok(Ok(()))) {
            let status = Status::NotNeeded;
            lock(&unit.status).clone_from(&status);
            self.tell(News::Status { plugin: Arc::clone(id), status });
        }
        self.holder_changed();
    }

    pub fn move_parts(&self) {
        if self.parts_to_move().is_empty() {
            return;
        }
        let Some(shared) = self.me.upgrade() else { return };
        self.runtime.spawn(async move {
            for id in shared.parts_to_move() {
                shared.move_part(&id).await;
            }
        });
    }
}

impl Kernel {
    /// The installed plugins that say they are part of this one.
    pub fn parts_of(&self, head: &str) -> Vec<Arc<str>> {
        let book = lock(&self.0.book);
        let parts = book.packages.iter().filter(|(_, package)| package.manifest.part_of() == Some(head));
        parts.map(|(id, _)| Arc::clone(id)).collect()
    }
}
