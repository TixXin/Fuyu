use std::collections::BTreeMap;

use app_kernel::{Plugin, Status, SwitchAction, SwitchError, SwitchOutcome, SwitchSnapshot, SwitchStart};

use super::{Failure, Market, PluginRuntime, Stuck};

fn blocked(plugin: &Plugin, switch: &SwitchSnapshot) -> bool {
    plugin.runtime == PluginRuntime::Node
        && plugin.manifest.is_some()
        && switch.saved_on()
        && switch.runtime_blocked()
        && switch.can_retry()
        && matches!(&plugin.status, Status::Broken { why } if why == Status::NODE_UNAVAILABLE)
}

struct Notice<'a> {
    market: &'a Market,
    original: &'a SwitchSnapshot,
    failure: Failure,
    stuck: Option<Stuck>,
}

impl Notice<'_> {
    fn clear(&self, current: &SwitchSnapshot) -> bool {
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
        let mut now = self.market.now();
        if now.doing.contains_key(id)
            || !now.retrying.contains(id)
            || now.node_failures.get(id) != Some(&self.failure)
            || now.stuck.get(id) != self.stuck.as_ref()
        {
            return false;
        }
        now.node_failures.remove(id);
        let paired = match self.failure {
            Failure::Network(_) => matches!(self.stuck, Some(Stuck::Offline(_))),
            Failure::DiskFull | Failure::Disk(_) | Failure::BadPath => matches!(self.stuck, Some(Stuck::Disk(_))),
            _ => matches!(self.stuck, Some(Stuck::Refused(_))),
        };
        if paired {
            now.stuck.remove(id);
        }
        true
    }
}

impl Drop for Notice<'_> {
    fn drop(&mut self) {
        let id = self.original.id();
        let mut now = self.market.now();
        if !now.doing.contains_key(id) {
            now.retrying.remove(id);
        }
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
        let notice = if !now.doing.contains_key(id) && let Some(failure) = now.node_failures.get(id).cloned() {
            if !now.retrying.insert(id.to_owned()) {
                continue;
            }
            Some(Notice { market, original, failure, stuck: now.stuck.get(id).cloned() })
        } else {
            None
        };
        pending.push((plugin, original, notice));
    }
    let mut resolved = BTreeMap::new();
    for (plugin, original, notice) in pending {
        if !market.allows_installed(plugin)
            || market.kernel.status(original.id()).as_ref() != Some(&plugin.status)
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
            changed |= notice.clear(&current);
        }
    }
    drop(resolved);
    if changed {
        (market.tell)();
    }
}
