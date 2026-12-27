use std::{
    collections::BTreeMap,
    sync::{Arc, Weak},
};

use fuyu_api::{Manifest, PluginRuntime, Point};

use crate::{Kernel, Status, Why, is_plugin_id, is_version, lock, paper::Written};

pub type PluginStates = BTreeMap<String, PluginRecord>;

#[derive(Clone, Debug)]
pub enum PluginRecord {
    Installed(PluginState),
    Unknown,
}

#[derive(Clone, Debug)]
pub struct PluginState {
    pub version: Option<String>,
    pub since: u64,
    pub runtime: PluginRuntime,
    pub off: Option<Why>,
    pub paused: bool,
    pub runtime_blocked: bool,
    pub update_pending: bool,
    pub status: Option<Status>,
    declarations: Option<Declarations>,
}

#[derive(Clone, Debug)]
struct Declarations {
    owner: Weak<Manifest>,
    widgets: Vec<String>,
}

impl PluginState {
    pub fn saved_on(&self) -> bool {
        self.off.is_none()
    }

    pub fn declares_widget(&self, widget: &str) -> Option<bool> {
        let declarations = self.declarations.as_ref()?;
        Some(declarations.widgets.iter().any(|id| id == widget))
    }

    pub fn same_package(&self, other: &Self) -> Option<bool> {
        let owner = &self.declarations.as_ref()?.owner;
        Some(owner.ptr_eq(&other.declarations.as_ref()?.owner))
    }

    pub fn matches_manifest(&self, manifest: &Arc<Manifest>) -> Option<bool> {
        let owner = &self.declarations.as_ref()?.owner;
        Some(owner.ptr_eq(&Arc::downgrade(manifest)))
    }
}

fn reason_without_details(why: &Why) -> Why {
    match why {
        Why::User => Why::User,
        Why::Paused => Why::Paused,
        Why::Faults { .. } => Why::Faults { detail: String::new() },
        Why::Revoked { .. } => Why::Revoked { detail: String::new() },
    }
}

fn status_without_details(status: &Status) -> Status {
    match status {
        Status::Off { why } => Status::Off { why: why.as_ref().map(reason_without_details) },
        Status::Waiting { .. } => Status::Waiting { why: String::new() },
        Status::Broken { why } if why == Status::NODE_UNAVAILABLE => status.clone(),
        Status::Broken { .. } => Status::Broken { why: String::new() },
        Status::NotNeeded | Status::Idle | Status::Starting | Status::Running | Status::Updating => {
            status.clone()
        }
    }
}

impl Kernel {
    pub fn plugin_states(&self) -> PluginStates {
        let folders = self.0.packages();
        let book = lock(&self.0.book);
        let mut states: PluginStates = book.roster.skipped().into_iter()
            .filter(|id| is_plugin_id(id))
            .map(|id| (id, PluginRecord::Unknown))
            .collect();
        for (id, entry) in &book.roster.plugins {
            let declarations = book.packages.get(id.as_str()).and_then(|package| {
                let manifest = &package.manifest;
                if manifest.id != *id
                    || manifest.runtime != entry.runtime
                    || manifest.version != entry.version
                    || package.folder != folders.join(&entry.folder)
                {
                    return None;
                }
                let widgets = manifest.points.iter()
                    .filter(|point| point.kind == Point::Widget)
                    .map(|point| point.id.clone())
                    .collect();
                Some(Declarations { owner: Arc::downgrade(manifest), widgets })
            });
            let status = book.units.get(id.as_str())
                .map(|unit| status_without_details(&lock(&unit.status)));
            let state = PluginState {
                version: is_version(&entry.version).then(|| entry.version.clone()),
                since: entry.since,
                runtime: entry.runtime,
                off: entry.off.as_ref().map(reason_without_details),
                paused: book.roster.paused.contains(id),
                runtime_blocked: book.roster.missing_runtime.contains(id),
                update_pending: entry.updating.is_some(),
                status,
                declarations,
            };
            states.insert(id.clone(), PluginRecord::Installed(state));
        }
        states
    }
}

#[cfg(test)]
mod tests;
