use std::{collections::BTreeMap, sync::Arc};

use app_kernel::{Plugin, Status, SwitchAction, SwitchError, SwitchOutcome, SwitchSnapshot, SwitchStart};

use super::{Market, Message, NodeFailure, PluginRuntime};

fn blocked(plugin: &Plugin, switch: &SwitchSnapshot) -> bool {
    plugin.runtime == PluginRuntime::Node
        && plugin.manifest.is_some()
        && switch.saved_on()
        && switch.runtime_blocked()
        && switch.can_retry()
        && matches!(&plugin.status, Status::Broken { why } if why == Status::NODE_UNAVAILABLE)
}

struct Notice<'a> {
    original: &'a SwitchSnapshot,
    claim: Arc<()>,
}

impl Notice<'_> {
    fn owns(&self, failure: &NodeFailure) -> bool {
        failure.recovery.ptr_eq(&Arc::downgrade(&self.claim))
    }

    fn taken_over(&self, market: &Market) -> bool {
        market.now().node_failures.get(self.original.id())
            .is_some_and(|failure| failure.retrying() && !self.owns(failure))
    }

    fn clear(&self, market: &Market, current: &SwitchSnapshot) -> bool {
        if !self.original.same_installation(current)
            || !current.saved_on()
            || current.paused()
            || current.hunted()
            || current.update_pending()
            || current.runtime_blocked()
        {
            return false;
        }
        let id = self.original.id();
        let mut now = market.now();
        let Some(failure) = now.node_failures.get(id) else { return false };
        if now.doing.contains_key(id) || !self.owns(failure) {
            return false;
        }
        if matches!(failure.message, Message::Paired) {
            now.stuck.remove(id);
        }
        now.node_failures.remove(id);
        true
    }
}

fn unblocked(id: &str, result: Result<SwitchOutcome, SwitchError>) -> bool {
    match result {
        Ok(SwitchOutcome::Enabled { start, .. }) => match start {
            SwitchStart::Requested => {
                log::debug!("{id}: requested a start after Node preparation");
                true
            }
            SwitchStart::NotNeeded => true,
            SwitchStart::RuntimeBlocked => false,
            SwitchStart::Unavailable => {
                log::warn!("{id}: plugin unavailable after Node preparation");
                false
            }
        },
        Ok(SwitchOutcome::Unchanged | SwitchOutcome::Disabled | SwitchOutcome::DisabledCleanupFailed) => false,
        Err(SwitchError::Conflict | SwitchError::NotInstalled | SwitchError::Busy) => false,
        Err(error) => {
            log::warn!("{id}: Node recovery skipped: {error:?}");
            false
        }
    }
}

pub(super) async fn recover(market: &Market) {
    let installed = market.kernel.plugins_with_switches();
    let mut pending = Vec::new();
    for (plugin, original) in &installed {
        if !blocked(plugin, original) || !market.allows_installed(plugin) {
            continue;
        }
        let id = original.id();
        let mut now = market.now();
        let notice = if !now.doing.contains_key(id) && let Some(failure) = now.node_failures.get_mut(id) {
            if failure.retrying() {
                continue;
            }
            let claim = Arc::new(());
            failure.recovery = Arc::downgrade(&claim);
            Some(Notice { original, claim })
        } else {
            None
        };
        pending.push((plugin, original, notice));
    }
    let mut resolved = BTreeMap::new();
    for (plugin, original, notice) in pending {
        if !market.allows_installed(plugin)
            || market.kernel.status(original.id()).as_ref() != Some(&plugin.status)
            || notice.as_ref().is_some_and(|notice| notice.taken_over(market))
        {
            continue;
        }
        let result = market.kernel.apply_plugin_switch(original, SwitchAction::Retry).await;
        if unblocked(original.id(), result) && let Some(notice) = notice {
            resolved.insert(original.id(), notice);
        }
    }
    if resolved.is_empty() {
        return;
    }
    let mut changed = false;
    for (plugin, current) in market.kernel.plugins_with_switches() {
        if let Some(notice) = resolved.remove(current.id())
            && market.allows_installed(&plugin)
        {
            changed |= notice.clear(market, &current);
        }
    }
    drop(resolved);
    if changed {
        (market.tell)();
    }
}
