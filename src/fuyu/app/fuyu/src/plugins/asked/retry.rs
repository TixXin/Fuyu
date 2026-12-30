use std::sync::Arc;

use app_kernel::{Kernel, SwitchAction, SwitchError, SwitchOutcome, SwitchSnapshot, SwitchStart};

use super::Bridge;

impl Bridge {
    pub(super) fn prepare_retry(
        &self,
        plugin: &str,
    ) -> Option<impl Future<Output = Result<SwitchOutcome, SwitchError>> + use<>> {
        let kernel = self.kernel()?;
        let Some((_, target)) = kernel.plugins_with_switches().into_iter()
            .find(|(entry, _)| &*entry.id == plugin)
        else {
            log::debug!("plugins: retry skipped for missing plugin {plugin}");
            return None;
        };
        Self::prepare_retry_switch(kernel, target)
    }

    pub(in crate::plugins) fn prepare_retry_switch(
        kernel: Arc<Kernel>,
        target: SwitchSnapshot,
    ) -> Option<impl Future<Output = Result<SwitchOutcome, SwitchError>> + use<>> {
        if !target.can_retry() {
            log::debug!("plugins: {} is not eligible for retry", target.id());
            return None;
        }
        Some(async move { kernel.apply_plugin_switch(&target, SwitchAction::Retry).await })
    }
}

pub(super) fn report(plugin: &str, result: Result<SwitchOutcome, SwitchError>) {
    match result {
        Ok(SwitchOutcome::Unchanged) => log::debug!("plugins: retry left {plugin} unchanged"),
        Ok(SwitchOutcome::Enabled { start, .. }) => match start {
            SwitchStart::Requested => log::debug!("plugins: requested a start for {plugin}"),
            SwitchStart::RuntimeBlocked => log::warn!("plugins: runtime missing for {plugin}"),
            SwitchStart::NotNeeded => log::debug!("plugins: start conditions unmet for {plugin}"),
            SwitchStart::Unavailable => log::warn!("plugins: start channel unavailable for {plugin}"),
        },
        Ok(SwitchOutcome::Disabled) => log::warn!("plugins: unexpected disable on retry for {plugin}"),
        Ok(SwitchOutcome::DisabledCleanupFailed) => {
            log::warn!("plugins: {plugin} disabled with cleanup pending on retry");
        }
        Err(SwitchError::Busy) => log::debug!("plugins: retry skipped while {plugin} is busy"),
        Err(why @ (SwitchError::Conflict | SwitchError::NotInstalled | SwitchError::UserDisabled
            | SwitchError::Paused | SwitchError::Revoked)) => {
            log::debug!("plugins: retry no longer applies to {plugin}: {why:?}");
        }
        Err(why) => log::warn!("plugins: retry failed for {plugin}: {why:?}"),
    }
}
