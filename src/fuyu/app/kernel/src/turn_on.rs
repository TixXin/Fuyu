use std::sync::Arc;

use crate::{hunt::Hunt, kernel::Kernel, lock, roster::Why};

impl Kernel {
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
            shared.wake(&id);
            Ok(())
        })
        .await
    }
}
