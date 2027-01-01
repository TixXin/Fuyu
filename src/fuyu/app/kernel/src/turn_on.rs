mod apply;
mod incident;
mod snapshot;

#[cfg(test)]
mod tests;

pub use apply::{SwitchAction, SwitchError, SwitchOutcome, SwitchStart};
pub(crate) use incident::Incident;
pub use snapshot::{SwitchReason, SwitchSnapshot};

use std::sync::Arc;

use crate::{hunt::Hunt, kernel::Kernel, ledger::Undo, lock, roster::Why, shared::{Book, Shared}, unit::Msg};

impl Shared {
    pub(crate) async fn turn_off(&self, id: &Arc<str>, why: Why) -> Result<(), String> {
        let unit = self.unit(id).ok_or("Fuyu is closing")?;
        let _one_at_a_time = unit.gate.lock_owned().await;
        let prior = {
            if !self.same_unit(id, &unit) {
                return Err(format!("{id} was uninstalled"));
            }
            lock(&self.book).roster.plugins.get(&**id).and_then(|entry| entry.off.clone())
        };
        let why = if matches!(why, Why::Faults { .. }) { prior.unwrap_or(why) } else { why };
        self.turn_off_locked(id, why).await
    }

    pub(crate) async fn turn_off_locked(&self, id: &Arc<str>, why: Why) -> Result<(), String> {
        self.turn_off_if_locked(id, why, |_| true).await.map(drop)
    }

    pub(crate) async fn turn_off_if_locked(
        &self, id: &Arc<str>, why: Why, current: impl FnOnce(&Book) -> bool,
    ) -> Result<bool, String> {
        let undo = Undo::after(Some(&why));
        let there = {
            let mut book = lock(&self.book);
            if !current(&book) {
                return Ok(false);
            }
            let result = book.roster.change(|roster| roster.turn_off(id, why.clone()));
            if matches!(result, Ok(true)) && let Some(unit) = book.units.get(id) {
                unit.gate.incident.end();
            }
            result
        };
        if !there.map_err(|error| error.to_string())? {
            return Err(format!("{id} is not installed"));
        }
        let released = self.ask_unit(id, |done| Msg::Off { why: Some(why), done }).await?;
        self.put_back(Some(id), undo).await;
        self.holder_changed();
        released.map(|()| true)
    }
}

impl Kernel {
    pub async fn turn_off(&self, plugin: &str, why: Why) -> Result<(), String> {
        let id: Arc<str> = plugin.into();
        self.steadily(move |shared| async move { shared.turn_off(&id, why).await }).await
    }

    pub async fn turn_on(&self, plugin: &str) -> Result<(), String> {
        self.turn_on_after(plugin, false).await
    }

    pub async fn no_longer_revoked(&self, plugin: &str) -> Result<(), String> {
        self.turn_on_after(plugin, true).await
    }

    async fn turn_on_after(&self, plugin: &str, was_revoked: bool) -> Result<(), String> {
        let id: Arc<str> = plugin.into();
        self.steadily(move |shared| async move {
            let unit = shared.unit(&id).ok_or("Fuyu is closing")?;
            let _one_at_a_time = unit.gate.lock_owned().await;
            if !shared.same_unit(&id, &unit) {
                return Err(format!("{id} was uninstalled"));
            }
            let hunted = |hunt: &Hunt| hunt.paused.iter().any(|paused| **paused == *id);
            if lock(&shared.book).hunting.now().is_some_and(hunted) {
                return Err(format!("{id} is off while the bad plugin is searched"));
            }
            let off = lock(&shared.book).roster.plugins.get(&*id).and_then(|entry| entry.off.clone());
            match off {
                Some(Why::Revoked { detail }) if !was_revoked => {
                    return Err(format!("{id} was withdrawn: {detail}"));
                }
                Some(Why::Revoked { .. }) => {}
                _ if was_revoked => return Ok(()),
                _ => {}
            }
            shared.ask_unit(&id, Msg::Released).await??;
            shared.read_again(&id)?;
            let there = lock(&shared.book).roster.change(|roster| {
                roster.paused.remove(&*id);
                roster
                    .plugins
                    .get_mut(&*id)
                    .map(|entry| entry.off = None)
                    .is_some()
            });
            if !there.map_err(|error| error.to_string())? {
                return Err(format!("{id} is not installed"));
            }
            unit.gate.incident.end();
            shared.wake(&id);
            Ok(())
        })
        .await
    }
}
