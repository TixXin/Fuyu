use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Weak},
};

use app_kernel::{Kernel, Plugin, PluginRecord, PluginState, Status, Why};
use fuyu_api::{Manifest, PluginRuntime, Point};

use super::{Conflict, NoticeEdit, NoticeSaveError, Unavailable};
use crate::Offer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeSourceState {
    NoKernel,
    Missing,
    Unknown,
    Disabled,
    Paused,
    Blocked,
    Ready(PluginRuntime),
}

use NoticeSourceState::{Blocked, Disabled, Missing, NoKernel, Paused, Ready, Unknown};

#[derive(Clone)]
struct Package {
    manifest: Weak<Manifest>,
    runtime: PluginRuntime,
    since: u64,
    banners: BTreeSet<String>,
}

impl Package {
    fn same(&self, other: &Self) -> bool {
        self.runtime == other.runtime
            && self.since == other.since
            && self.manifest.ptr_eq(&other.manifest)
    }

    fn declares(&self, id: Option<&str>) -> bool {
        match id {
            Some(id) => self.banners.contains(id),
            None => !self.banners.is_empty(),
        }
    }
}

fn identify<'a>(plugin: &'a Plugin, state: &PluginState) -> Result<&'a Arc<Manifest>, NoticeSourceState> {
    if !state.saved_on() {
        return Err(Disabled);
    }
    if state.paused || matches!(state.status, Some(Status::Off { why: Some(Why::Paused) })) {
        return Err(Paused);
    }
    if state.runtime_blocked || state.update_pending || !app_kernel::supports_runtime(state.runtime)
        || matches!(state.status, Some(Status::Updating | Status::Broken { .. }))
    {
        return Err(Blocked);
    }
    let manifest = plugin.manifest.as_ref().ok_or(Unknown)?;
    if matches!(state.status, None | Some(Status::Off { .. }))
        || !app_kernel::is_plugin_id(&plugin.id)
        || manifest.id != plugin.id.as_ref()
        || manifest.runtime != state.runtime
        || plugin.runtime != state.runtime
        || plugin.since != state.since
        || state.version.as_deref() != Some(plugin.version.as_str())
        || state.matches_manifest(manifest) != Some(true)
    {
        return Err(Unknown);
    }
    Ok(manifest)
}

#[derive(Clone, Default)]
pub(super) struct Catalog {
    packages: BTreeMap<String, Result<Package, NoticeSourceState>>,
    pub(super) offers: Vec<Offer>,
}

impl Catalog {
    pub(super) fn read(kernel: &Kernel) -> Self {
        let plugins = kernel.plugins();
        let states = kernel.plugin_states();
        let mut catalog = Self::default();
        for id in states.keys() {
            catalog.packages.insert(id.clone(), Err(Unknown));
        }
        for plugin in plugins {
            let id = plugin.id.as_ref();
            let Some(PluginRecord::Installed(state)) = states.get(id) else { continue };
            match identify(&plugin, state) {
                Ok(manifest) => catalog.add(manifest, state.since),
                Err(reason) => {
                    catalog.packages.insert(id.to_owned(), Err(reason));
                }
            }
        }
        catalog
    }

    fn add(&mut self, manifest: &Arc<Manifest>, since: u64) {
        let mut banners = BTreeSet::new();
        for point in &manifest.points {
            if point.kind == Point::Banner && !point.id.trim().is_empty() && banners.insert(point.id.clone()) {
                self.offers.push(Offer {
                    key: format!("{}#{}", manifest.id, point.id),
                    title: point.title.clone(),
                    from: manifest.title.clone(),
                });
            }
        }
        if banners.is_empty() {
            self.packages.remove(&manifest.id);
            return;
        }
        let package = Package {
            manifest: Arc::downgrade(manifest),
            runtime: manifest.runtime,
            since,
            banners,
        };
        self.packages.insert(manifest.id.clone(), Ok(package));
    }

    fn package(&self, plugin: &str, id: Option<&str>) -> Result<&Package, NoticeSourceState> {
        let package = self.packages.get(plugin).ok_or(Missing)?.as_ref().map_err(|state| *state)?;
        if !package.declares(id) {
            return Err(Missing);
        }
        Ok(package)
    }

    pub(super) fn state(catalog: Option<&Self>, plugin: &str, id: &str) -> NoticeSourceState {
        let Some(catalog) = catalog else { return NoKernel };
        match catalog.package(plugin, Some(id)) {
            Ok(package) => Ready(package.runtime),
            Err(state) => state,
        }
    }

    pub(super) fn check(&self, original: Option<&Self>, edit: &NoticeEdit) -> Result<(), NoticeSaveError> {
        let verify = |plugin: &str, id: Option<&str>| {
            let now = self.package(plugin, id).map_err(|state| match state {
                Missing | Disabled => Conflict,
                _ => Unavailable,
            })?;
            if let Some(original) = original {
                let before = original.package(plugin, id).map_err(|_| Unavailable)?;
                if !before.same(now) {
                    return Err(Conflict);
                }
            }
            Ok(())
        };
        for (plugin, id) in edit.sources.keys() {
            verify(plugin, Some(id))?;
        }
        for plugin in edit.switches.keys().chain(edit.order.iter().flatten()) {
            verify(plugin, None)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
