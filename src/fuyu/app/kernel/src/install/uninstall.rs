use std::sync::Arc;

use super::{GONE, blocking};
use crate::{
    Kernel, News, SwitchError, SwitchSnapshot, files,
    ledger::Undo,
    lock,
    shared::{Shared, UnitHandle},
    unit::Msg,
};

enum DataPolicy {
    Clear,
    Keep,
    KeepAndFlushAll,
}

enum RemovalError {
    Release(String),
    Save(String),
    Leftovers,
}

impl From<String> for RemovalError {
    fn from(why: String) -> Self {
        Self::Release(why)
    }
}

impl Kernel {
    pub async fn uninstall_checked(
        &self,
        expected: &SwitchSnapshot,
        keep_data: bool,
    ) -> Result<(), SwitchError> {
        let expected = expected.clone();
        self.steadily(move |shared| async move {
            Ok(shared.uninstall_checked(&expected, keep_data).await)
        })
        .await
        .map_err(|_| SwitchError::Interrupted)?
    }
}

impl Shared {
    async fn uninstall_checked(
        &self,
        expected: &SwitchSnapshot,
        keep_data: bool,
    ) -> Result<(), SwitchError> {
        let unit = expected.uninstall_target(self)?;
        let _changing = self.changes.try_read().map_err(|_| SwitchError::Busy)?;
        let _gate = unit.gate.serial.try_lock().map_err(|_| SwitchError::Busy)?;
        expected.uninstall_target(self)?;
        let id = Arc::from(expected.id());
        let data = if keep_data { DataPolicy::Keep } else { DataPolicy::Clear };
        self.uninstall_locked(&id, &unit, data).await.map_err(|error| match error {
            RemovalError::Save(_) => SwitchError::SaveFailed,
            RemovalError::Release(_) | RemovalError::Leftovers => SwitchError::ReleaseFailed,
        })
    }

    pub async fn uninstall(&self, id: &Arc<str>, keep_data: bool) -> Result<(), String> {
        let _changing = self.changes.read().await;
        let unit = self.unit(id).ok_or(GONE)?;
        let _one_at_a_time = unit.gate.lock_owned().await;
        if !self.same_unit(id, &unit) {
            return Err(format!("{id} was uninstalled"));
        }
        if keep_data {
            self.may_update(id)?;
        }
        if !lock(&self.book).roster.plugins.contains_key(&**id) {
            if lock(&self.systems).forgetting(id) {
                return self.finish_cleanup(id).await.map(drop);
            }
            return Err(format!("{id} is not installed"));
        }
        let data = if keep_data { DataPolicy::KeepAndFlushAll } else { DataPolicy::Clear };
        match self.uninstall_locked(id, &unit, data).await {
            Ok(()) | Err(RemovalError::Leftovers) => Ok(()),
            Err(RemovalError::Release(why) | RemovalError::Save(why)) => Err(why),
        }
    }

    async fn uninstall_locked(
        &self,
        id: &Arc<str>,
        unit: &UnitHandle,
        data: DataPolicy,
    ) -> Result<(), RemovalError> {
        self.ask_unit(id, |done| Msg::Off { why: None, done })
            .await??;
        self.close_files(id).await?;
        self.put_back(Some(id), Undo::Everything).await;
        let removed = {
            let mut book = lock(&self.book);
            let written = book.roster.change(|roster| {
                roster.plugins.remove(&**id);
                roster.leave(id, &|thing| self.falls_back(thing));
            });
            written.map_err(|error| RemovalError::Save(error.to_string()))?;
            book.roster.missing_runtime.remove(&**id);
            book.roster.suspended.remove(&**id);
            let _ = unit.tx.send(Msg::Quit);
            book.packages.remove(id)
        };
        let mut folders = vec![self.packages().join(&**id), self.tapes(id)];
        let mut incomplete = false;
        let cleanup = match data {
            DataPolicy::Keep => self.store.flush_for(&self.kept(id, "")).await.map_err(RemovalError::Save),
            DataPolicy::KeepAndFlushAll => {
                self.store.flush().await;
                Ok(())
            }
            DataPolicy::Clear => {
                let forgotten = lock(&self.book).keys.forget(id);
                if let Err(error) = forgotten {
                    incomplete = true;
                    self.trouble(Some(id), format!("its shortcuts were left behind: {error}"));
                }
                let forgotten_elsewhere = self.forget_elsewhere(id).await;
                self.store.forget(&self.kept(id, "")).await;
                folders.extend([self.data(id), self.kept(id, ""), self.snapshots(id)]);
                let log = self.log_of(id);
                for path in [log.with_extension("old.log"), log] {
                    self.store.forget(&path).await;
                    folders.push(path);
                }
                forgotten_elsewhere.map_err(RemovalError::Release)
            }
        };
        let trash = self.trash();
        let left = blocking(move || {
            let failed = folders.iter().filter_map(|folder| {
                files::discard(folder, &trash)
                    .err()
                    .map(|error| format!("{}: {error}", folder.display()))
            });
            Ok(failed.collect::<Vec<_>>())
        })
        .await;
        lock(&self.book).units.remove(id);
        for trouble in left? {
            incomplete = true;
            self.trouble(Some(id), format!("something was left behind: {trouble}"));
        }
        self.holder_changed_after(removed.as_ref().map_or(&[], |p| p.manifest.provides.as_slice()));
        self.tell(News::Plugins);
        cleanup?;
        if incomplete {
            return Err(RemovalError::Leftovers);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
