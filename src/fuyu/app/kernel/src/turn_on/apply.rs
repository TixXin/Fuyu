use std::sync::Arc;

use tokio::time::timeout;

use super::{SwitchSnapshot, incident::RetryWake};
use crate::{
    Kernel, News, Package, Status, Why,
    ledger::Undo,
    lock,
    shared::{Shared, UnitHandle},
    unit::Msg,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchAction {
    Enable,
    Disable,
    Retry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchStart {
    Requested,
    RuntimeBlocked,
    NotNeeded,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchOutcome {
    Unchanged,
    Enabled { written: bool, start: SwitchStart },
    Disabled,
    DisabledCleanupFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchError {
    NotInstalled,
    Conflict,
    Unavailable,
    Busy,
    Revoked,
    Paused,
    UserDisabled,
    ReadFailed,
    ReleaseFailed,
    SaveFailed,
    Interrupted,
}

impl Kernel {
    pub async fn apply_plugin_switch(
        &self,
        expected: &SwitchSnapshot,
        action: SwitchAction,
    ) -> Result<SwitchOutcome, SwitchError> {
        let shared = Arc::clone(&self.0);
        let expected = expected.clone();
        self.0
            .runtime
            .spawn(async move { shared.apply_switch(&expected, action).await })
            .await
            .map_err(|_| SwitchError::Interrupted)?
    }
}

impl Shared {
    fn switch_target(
        &self,
        expected: &SwitchSnapshot,
        action: SwitchAction,
    ) -> Result<UnitHandle, SwitchError> {
        let book = lock(&self.book);
        let unit = expected.target(self, &book)?;
        expected.check_status(&book, &lock(&unit.status), action)?;
        Ok(unit)
    }

    async fn apply_switch(
        &self,
        expected: &SwitchSnapshot,
        action: SwitchAction,
    ) -> Result<SwitchOutcome, SwitchError> {
        let _changing = self.changes.try_read().map_err(|_| SwitchError::Busy)?;
        let unit = self.switch_target(expected, action)?;
        if !expected.needed(action)? {
            return Ok(SwitchOutcome::Unchanged);
        }
        let _gate =
            timeout(self.limits.update_wait, unit.gate.lock_owned()).await.map_err(|_| SwitchError::Busy)?;
        let id: Arc<str> = expected.id().into();
        let outcome = if action == SwitchAction::Disable {
            self.save_switch(expected, action, None)?;
            self.stop_disabled(&id).await
        } else {
            self.switch_target(expected, action)?;
            match timeout(self.limits.ask, self.ask_unit(&id, Msg::Released)).await {
                Ok(Ok(Ok(()))) => {}
                Ok(Ok(Err(_))) => return Err(SwitchError::ReleaseFailed),
                _ => return Err(SwitchError::Unavailable),
            }
            let reread = expected.reread(self).await?;
            let _hunt = self.hunting.try_lock().map_err(|_| SwitchError::Busy)?;
            let start = match self.save_switch(expected, action, reread)? {
                Some(retry) => retry.wake(self),
                None => {
                    self.wake(&id);
                    self.switch_start(&id, &unit)
                }
            };
            SwitchOutcome::Enabled { written: !expected.saved_on(), start }
        };
        self.tell(News::Plugins);
        Ok(outcome)
    }

    fn save_switch(
        &self,
        expected: &SwitchSnapshot,
        action: SwitchAction,
        reread: Option<Arc<Package>>,
    ) -> Result<Option<RetryWake>, SwitchError> {
        let mut book = lock(&self.book);
        let unit = expected.target(self, &book)?;
        let status = lock(&unit.status);
        expected.check_status(&book, &status, action)?;
        let id = expected.id();
        if action == SwitchAction::Disable {
            book.roster
                .change(|roster| roster.turn_off(id, Why::User))
                .map_err(|_| SwitchError::SaveFailed)?;
            unit.gate.incident.end();
            return Ok(None);
        }
        if !matches!(*status, Status::Off { .. } | Status::Broken { .. }) {
            return Err(SwitchError::Busy);
        }
        if !expected.saved_on() {
            book.roster
                .change(|roster| {
                    if let Some(entry) = roster.plugins.get_mut(id) {
                        entry.off = None;
                    }
                })
                .map_err(|_| SwitchError::SaveFailed)?;
        }
        book.roster.paused.remove(id);
        if let Some(package) = reread {
            book.packages.insert(Arc::clone(&package.id), package);
        }
        if action == SwitchAction::Retry {
            let package = Arc::clone(&book.packages[id]);
            let saved = SwitchSnapshot::capture(&book, &package.id, &status);
            Ok(Some(RetryWake { package, saved }))
        } else {
            unit.gate.incident.end();
            Ok(None)
        }
    }

    fn switch_start(&self, id: &Arc<str>, unit: &UnitHandle) -> SwitchStart {
        let book = lock(&self.book);
        if unit.tx.is_closed() {
            SwitchStart::Unavailable
        } else if book.roster.missing_runtime.contains(&**id) {
            SwitchStart::RuntimeBlocked
        } else if matches!(*lock(&unit.status), Status::NotNeeded) {
            SwitchStart::NotNeeded
        } else {
            SwitchStart::Requested
        }
    }

    async fn stop_disabled(&self, id: &Arc<str>) -> SwitchOutcome {
        let stop = self.ask_unit(id, |done| Msg::Off { why: Some(Why::User), done });
        let stopped = timeout(self.limits.ask, stop).await;
        let restore = self.put_back(Some(id), Undo::after(Some(&Why::User)));
        let restored = timeout(self.limits.ask, restore).await;
        self.holder_changed();
        if matches!(stopped, Ok(Ok(Ok(())))) && restored.is_ok() {
            SwitchOutcome::Disabled
        } else {
            SwitchOutcome::DisabledCleanupFailed
        }
    }
}
