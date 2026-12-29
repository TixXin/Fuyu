use std::collections::BTreeMap;

use app_kernel::{
    Plugin, Status, SwitchAction, SwitchError, SwitchOutcome, SwitchSnapshot, is_plugin_id,
    is_version, supports_runtime,
};
use futures::future::BoxFuture;
use fuyu_api::PluginRuntime;

use super::{Desk, plugin_patch};
use crate::{Card, FreshFacts, PluginPatchError};
use SwitchError::{Busy, Conflict, NotInstalled, Unavailable};

pub type SwitchTask = BoxFuture<'static, Result<SwitchOutcome, SwitchError>>;
pub type UninstallTask = BoxFuture<'static, Result<(), SwitchError>>;

struct Recorded {
    runtime: PluginRuntime,
    version: String,
    official: bool,
    expected: SwitchSnapshot,
    blocked: Option<SwitchError>,
}

impl Recorded {
    fn capture(plugin: &Plugin, expected: SwitchSnapshot) -> Self {
        Self {
            runtime: plugin.runtime,
            version: plugin.version.clone(),
            official: plugin.official,
            blocked: blocked(plugin, &expected),
            expected,
        }
    }

    fn control(&self) -> Result<&SwitchSnapshot, SwitchError> {
        match self.blocked {
            Some(reason) => Err(reason),
            None => Ok(&self.expected),
        }
    }
}

fn blocked(plugin: &Plugin, expected: &SwitchSnapshot) -> Option<SwitchError> {
    let mismatch = plugin.manifest.as_ref().is_some_and(|manifest| {
        manifest.id != expected.id()
            || manifest.runtime != plugin.runtime
            || manifest.version != plugin.version
    });
    if expected.id() != plugin.id.as_ref() || mismatch {
        return Some(Conflict);
    }
    if expected.update_pending() {
        return Some(Busy);
    }
    if !is_plugin_id(&plugin.id)
        || !is_version(&plugin.version)
        || !supports_runtime(plugin.runtime)
        || !expected.same_installation(expected)
    {
        return Some(Unavailable);
    }
    if plugin.manifest.is_none()
        && !matches!(plugin.status, Status::Broken { .. } | Status::Off { why: Some(_) })
    {
        return Some(Unavailable);
    }
    None
}

#[derive(Default)]
pub struct PluginSwitches {
    records: Option<BTreeMap<String, Recorded>>,
}

impl PluginSwitches {
    pub fn available(&self) -> bool {
        self.records.is_some()
    }

    fn record(&self, id: &str) -> Result<&Recorded, SwitchError> {
        self.records.as_ref().ok_or(Unavailable)?.get(id).ok_or(NotInstalled)
    }

    fn matching(&self, card: &Card) -> Result<&Recorded, SwitchError> {
        let record = self.record(&card.plugin)?;
        if record.runtime != card.runtime
            || record.version != card.version
            || record.official != card.official
        {
            return Err(Conflict);
        }
        Ok(record)
    }

    pub fn saved_on(&self, card: &Card) -> Option<bool> {
        let record = self.matching(card).ok()?;
        match record.blocked {
            None | Some(Busy) => Some(record.expected.saved_on()),
            Some(_) => None,
        }
    }

    pub fn for_card(&self, card: &Card) -> Result<&SwitchSnapshot, SwitchError> {
        self.matching(card)?.control()
    }

    pub fn current_for(&self, original: &SwitchSnapshot) -> Result<&SwitchSnapshot, SwitchError> {
        let current = self.record(original.id())?.control()?;
        if !original.same_installation(current) {
            return Err(Conflict);
        }
        Ok(current)
    }
}

pub(super) fn read(desk: &Desk) -> (FreshFacts, PluginSwitches) {
    let mut switches = PluginSwitches::default();
    let fresh = plugin_patch::read_with(desk, |kernel| {
        let records = switches.records.insert(BTreeMap::new());
        kernel
            .plugins_with_switches()
            .into_iter()
            .map(|(plugin, expected)| {
                records.insert(plugin.id.to_string(), Recorded::capture(&plugin, expected));
                plugin
            })
            .collect()
    });
    if let Some(records) = &mut switches.records {
        for (id, snapshot) in &fresh.snapshots {
            let reason = match snapshot {
                Err(PluginPatchError::Busy) => Busy,
                Err(PluginPatchError::Conflict) => Conflict,
                Err(PluginPatchError::NotInstalled) => NotInstalled,
                _ => continue,
            };
            if let Some(record) = records.get_mut(id) {
                record.blocked.get_or_insert(reason);
            }
        }
    }
    (fresh, switches)
}

pub(super) fn apply(desk: &Desk, expected: &SwitchSnapshot, action: SwitchAction) -> SwitchTask {
    let kernel = desk.plugin_kernel();
    let seller = desk.seller().ok();
    let expected = expected.clone();
    Box::pin(async move {
        let outcome = kernel.ok_or(Unavailable)?.apply_plugin_switch(&expected, action).await?;
        if matches!(outcome, SwitchOutcome::Enabled { .. }) && let Some(seller) = seller {
            seller.turned_on();
        }
        Ok(outcome)
    })
}

pub(super) fn uninstall_checked(desk: &Desk, expected: &SwitchSnapshot, keep_data: bool) -> UninstallTask {
    let kernel = desk.plugin_kernel();
    let expected = expected.clone();
    Box::pin(async move {
        kernel.ok_or(Unavailable)?.uninstall_checked(&expected, keep_data).await
    })
}

#[cfg(test)]
mod tests;
