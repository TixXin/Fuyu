use std::{collections::BTreeSet, sync::Arc};

use crate::{
    Kernel, Package, SettingsError, lock, paper::Written,
    shared::{Book, UnitHandle},
};
use SettingsError::{Busy, Conflict, NotInstalled, Unavailable};

struct Provider<'a> {
    id: &'a str,
    unit: UnitHandle,
    package: Arc<Package>,
}

impl<'a> Provider<'a> {
    fn capture(book: &Book, id: &'a str) -> Result<Self, SettingsError> {
        if !book.roster.plugins.contains_key(id) {
            return Err(if book.roster.skipped().iter().any(|key| key == id) {
                Unavailable
            } else {
                NotInstalled
            });
        }
        let unit = book.units.get(id).ok_or(Unavailable)?.clone();
        let package = book.packages.get(id).ok_or(Unavailable)?.clone();
        Ok(Self { id, unit, package })
    }

    fn check(&self, book: &Book) -> Result<(), SettingsError> {
        let unit = book.units.get(self.id).ok_or(Conflict)?;
        if !unit.tx.same_channel(&self.unit.tx)
            || !Arc::ptr_eq(&unit.gate, &self.unit.gate)
            || !book.packages.get(self.id).is_some_and(|now| Arc::ptr_eq(now, &self.package))
        {
            return Err(Conflict);
        }
        if unit.tx.is_closed() {
            return Err(Unavailable);
        }
        let entry = book.roster.plugins.get(self.id).ok_or(NotInstalled)?;
        if entry.updating.is_some() {
            return Err(Busy);
        }
        Ok(())
    }
}

impl Kernel {
    pub fn try_with_installed_providers<T>(
        &self,
        ids: BTreeSet<&str>,
        write: impl FnOnce() -> T,
    ) -> Result<T, SettingsError> {
        let _changing = self.0.changes.try_read().map_err(|_| Busy)?;
        let providers = {
            let book = lock(&self.0.book);
            ids.into_iter().map(|id| Provider::capture(&book, id)).collect::<Result<Vec<_>, _>>()?
        };
        let mut held = Vec::with_capacity(providers.len());
        for provider in &providers {
            held.push(provider.unit.gate.serial.try_lock().map_err(|_| Busy)?);
        }
        {
            let book = lock(&self.0.book);
            for provider in &providers {
                provider.check(&book)?;
            }
        }
        Ok(write())
    }
}

#[cfg(test)]
mod tests;
