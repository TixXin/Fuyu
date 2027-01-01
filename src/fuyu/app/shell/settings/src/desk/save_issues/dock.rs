use std::sync::{Arc, Weak};

use app_kernel::{SwitchSnapshot, is_plugin_id};
use app_shell_core::pages::layout::Dock;
use fuyu_api::{Manifest, PluginRuntime};

use super::{SaveId, SaveIssue, SaveIssues, SaveOutcome, SaveRequest, SaveSnapshot, SaveTarget};
use crate::Source;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DockAction {
    Save,
    Restore,
    Undo,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DockChange {
    pub(crate) page: Option<Box<str>>,
    pub(crate) runtime: Option<PluginRuntime>,
    pub(crate) before: Dock,
    pub(crate) target: Dock,
    pub(crate) action: DockAction,
}

impl DockChange {
    pub(crate) fn new(
        page: &str, runtime: Option<PluginRuntime>, before: Dock, target: Dock, action: DockAction,
    ) -> Self {
        let valid = if runtime.is_none() {
            page == "fuyu#home"
        } else {
            page.len() <= 256 && page.split_once('#').is_some_and(|(id, key)| {
                is_plugin_id(id) && key.split('/').all(|part| {
                    !matches!(part, "" | "." | "..")
                        && part.chars().all(|c| c.is_alphanumeric() || "._-#".contains(c))
                })
            })
        };
        Self { page: valid.then(|| Box::from(page)), runtime, before, target, action }
    }

    pub(super) fn same_page(&self, other: &Self) -> bool {
        self.page.is_some() && self.page == other.page && self.runtime == other.runtime
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DockReceipt {
    Rejected,
    Full,
    Sides,
    Unchanged,
    Saved,
    Changed,
    SidesChanged,
    Unverified,
    Unknown,
}

impl DockReceipt {
    pub(crate) fn outcome(self) -> SaveOutcome {
        match self {
            Self::Rejected | Self::Full | Self::Sides | Self::Unchanged => SaveOutcome::NotWritten,
            Self::Saved => SaveOutcome::Saved,
            Self::Changed | Self::SidesChanged | Self::Unverified => SaveOutcome::NeedsCheck,
            Self::Unknown => SaveOutcome::Unknown,
        }
    }
}

#[derive(Debug)]
pub(crate) struct DockRecord {
    pub(crate) receipt: DockReceipt,
    pub(crate) owner: Option<Weak<Manifest>>,
}

pub(crate) fn installed(expected: &SwitchSnapshot, now: &SwitchSnapshot) -> bool {
    expected.id() == now.id() && expected.same_installation(now) && now.saved_on() && !now.paused()
        && !now.hunted() && !now.runtime_blocked() && !now.update_pending()
}

pub(crate) fn installation(source: &dyn Source, expected: &SwitchSnapshot) -> Option<Weak<Manifest>> {
    let kernel = source.review_desk()?.plugin_kernel()?;
    let (plugin, _) = kernel.plugins_with_switches().into_iter().find(|(_, now)| installed(expected, now))?;
    plugin.manifest.as_ref().map(Arc::downgrade)
}

pub(crate) fn refresh_position(source: &dyn Source) -> bool {
    source.review_desk().is_none_or(|desk| desk.kept.edit(|_| Ok(())).is_ok())
}

impl SaveIssue {
    pub(crate) fn dock(&self) -> Option<&DockChange> {
        let SaveTarget::Dock(change) = &self.target else { return None };
        Some(change)
    }

    pub(crate) fn dock_record(&self) -> Option<&DockRecord> {
        self.outcome?;
        self.id.0.completion.get()?.dock.as_ref()
    }

    pub(crate) fn dock_pending(&self, shown: &SaveSnapshot) -> bool {
        shown.omitted_pending > 0 || shown.entries.iter().any(|other| {
            other.outcome.is_none() && (other.id == self.id || self.target.same_field(&other.target))
        })
    }
}

impl SaveRequest {
    pub(crate) fn dock_source(&self, source: &dyn Source) -> bool {
        self.issues.as_ref().is_some_and(|log| log.same_source(source))
    }

    pub(crate) fn finish_dock(mut self, receipt: DockReceipt, owner: Option<Weak<Manifest>>) {
        self.dock = Some(DockRecord { receipt, owner });
        self.complete(receipt.outcome(), None);
    }
}

impl SaveIssues {
    pub(crate) fn same_source(&self, source: &dyn Source) -> bool {
        source.save_issues().is_some_and(|log| Arc::ptr_eq(&self.0, &log.0))
            && source.review_desk().is_none_or(|desk| Arc::ptr_eq(&self.0, &desk.save_issues.0))
    }

    pub(super) fn acknowledge_dock(&self, shown: &Arc<SaveSnapshot>, id: &SaveId) -> bool {
        let Some(state) = self.0.lock_shown(shown) else { return false };
        let Some(entry) = shown.entries.iter().find(|entry| entry.id == *id && entry.dock().is_some()) else { return false };
        if !entry.outcome.is_some_and(SaveOutcome::needs_attention) || entry.dock_pending(shown) {
            return false;
        }
        self.acknowledge_locked(state, id)
    }
}
