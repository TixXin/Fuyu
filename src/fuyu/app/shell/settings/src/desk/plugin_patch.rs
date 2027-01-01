mod snapshot;
#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    thread,
};

use app_kernel::{Kernel, Plugin, SettingIssue, SettingsError, SettingsSnapshot, Status};
use fuyu_api::{Manifest, Point, SettingKind};
use serde_json::Value;

use super::{Desk, card, home, offers, pages};
use crate::{Entry, Facts, Standing, Trouble, desktop, permissions, store};
pub use snapshot::{PluginEdits, PluginSnapshot};
use PluginPatchError::{Busy, Conflict, Invalid, NotInstalled, ReadFailed, Unavailable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginPatchError {
    NotInstalled,
    Busy,
    Conflict,
    Invalid(SettingIssue),
    InvalidPath,
    ReadFailed,
    TooLarge,
    SaveFailed,
    Unavailable,
}

impl From<SettingsError> for PluginPatchError {
    fn from(error: SettingsError) -> Self {
        match error {
            SettingsError::NotInstalled => NotInstalled,
            SettingsError::Busy => Busy,
            SettingsError::Conflict => Conflict,
            SettingsError::Invalid { reason, .. } => Invalid(reason),
            SettingsError::ReadFailed => ReadFailed,
            SettingsError::TooLarge { .. } => Self::TooLarge,
            SettingsError::SaveFailed => Self::SaveFailed,
            SettingsError::Unavailable => Unavailable,
        }
    }
}

#[derive(Default)]
pub struct FreshFacts {
    pub facts: Facts,
    pub snapshots: BTreeMap<String, Result<PluginSnapshot, PluginPatchError>>,
}

impl FreshFacts {
    pub(crate) fn read_only(facts: Facts) -> Self {
        let snapshots = facts.entries.iter().map(|entry| {
            let reason = if entry.values.failed { ReadFailed } else { Unavailable };
            (entry.plugin.clone(), Err(reason))
        }).collect();
        Self { facts, snapshots }
    }
}

impl Desk {
    pub(super) fn facts_with(
        &self,
        read: impl FnOnce(&Kernel, &[Plugin]) -> Vec<Entry>,
    ) -> Facts {
        self.facts_from(permissions::heard(self.granted()), Kernel::plugins, read)
    }

    fn facts_from(
        &self,
        permissions: Vec<Standing>,
        list: impl FnOnce(&Kernel) -> Vec<Plugin>,
        read: impl FnOnce(&Kernel, &[Plugin]) -> Vec<Entry>,
    ) -> Facts {
        let proxy_password = self.password().map(|password| password.is_kept());
        let at_login = self.login().and_then(|item| item.now());
        let waiting_cards = self.kept.read::<desktop::Waiting>(desktop::OLD).0.waiting;
        let shop = self.seller().ok().map(|seller| seller.shop());
        let updates = self.updater().map(|updater| updater.news());
        let safe = self.helper().and_then(|helper| helper.safe());
        let Ok(kernel) = self.kernel() else {
            return Facts {
                pages: vec![home()],
                proxy_password,
                at_login,
                permissions,
                trouble: Trouble {
                    safe,
                    ..Trouble::default()
                },
                waiting_cards,
                shop,
                updates,
                developing: self.developer_tools().read(&[]),
                ..Facts::default()
            };
        };
        let plugins = list(&kernel);
        self.art.keep(&plugins);
        let entries = read(&kernel, &plugins);
        let settings = store::settings_pages(&entries);
        let picked = |part| self.kept.get(part).ok().flatten().unwrap_or_default();
        let picks = super::Picks { plain: picked(super::PLAIN_PLUGINS), paged: picked(super::PAGE_PLUGINS), native_pages: self.native_pages.load(std::sync::atomic::Ordering::Relaxed) };
        let on = plugins.iter().filter(|plugin| !matches!(plugin.status, Status::Off { .. })).map(|plugin| Arc::clone(&plugin.id)).collect();
        Facts {
            developing: self.developer_tools().read(&plugins),
            entries,
            deputy: store::deputy(&kernel, &plugins),
            hooks: store::hooks(&kernel, &plugins),
            phones: self
                .phones()
                .map(|phones| phones.list())
                .unwrap_or_default(),
            commands: self.commands(&kernel, &plugins),
            pages: pages(&plugins),
            bar: offers(&plugins, Point::Collapsed),
            widgets: offers(&plugins, Point::Widget),
            waiting_cards,
            cards: plugins
                .into_iter()
                .map(|plugin| {
                    let listed = settings.contains(plugin.id.as_ref());
                    card(&kernel, &self.art, plugin, listed, &on, &picks)
                })
                .collect(),
            fonts: Vec::new(),
            proxy_password,
            at_login,
            permissions,
            trouble: Trouble {
                safe,
                is_running: true,
                step: kernel.hunt().map(|hunt| hunt.step),
            },
            shop,
            updates,
            roster: Default::default(),
        }
    }
}

fn worker<T: Send>(future: impl Future<Output = T> + Send) -> Result<T, PluginPatchError> {
    thread::scope(|scope| {
        thread::Builder::new()
            .name("plugin-settings".into())
            .spawn_scoped(scope, move || futures::executor::block_on(future))
            .map_err(|_| Unavailable)?
            .join()
            .map_err(|_| Unavailable)
    })
}

async fn load(kernel: &Kernel, item: &store::Declaration<'_>) -> Result<SettingsSnapshot, PluginPatchError> {
    let plugin = item.plugin;
    let manifest = item.manifest;
    if matches!(plugin.status, Status::Updating) {
        return Err(Busy);
    }
    if manifest.id != plugin.id.as_ref() || manifest.version != plugin.version || manifest.runtime != plugin.runtime {
        return Err(Conflict);
    }
    kernel.settings_snapshot(plugin.id.as_ref()).await.map_err(Into::into)
}

fn load_all(
    kernel: &Kernel,
    declared: &[store::Declaration<'_>],
) -> Vec<Result<SettingsSnapshot, PluginPatchError>> {
    if declared.is_empty() {
        return Vec::new();
    }
    worker(async {
        let mut batch = Vec::with_capacity(declared.len());
        for item in declared {
            batch.push(load(kernel, item).await);
        }
        batch
    }).unwrap_or_else(|error| vec![Err(error); declared.len()])
}

pub(super) fn read(desk: &Desk) -> FreshFacts {
    read_with(desk, Kernel::plugins)
}

pub(super) fn read_with(desk: &Desk, list: impl FnOnce(&Kernel) -> Vec<Plugin>) -> FreshFacts {
    let mut snapshots = BTreeMap::new();
    let facts = desk.facts_from(desk.granted_so_far(), list, |kernel, plugins| {
        for plugin in plugins.iter().filter(|plugin| plugin.manifest.is_none()) {
            let reason = if matches!(plugin.status, Status::Updating) { Busy } else { ReadFailed };
            snapshots.insert(plugin.id.to_string(), Err(reason));
        }
        let declared = store::declarations(plugins);
        let batch = load_all(kernel, &declared);
        declared.into_iter().zip(batch).map(|(item, result)| {
            let snapshot = result.and_then(|original| {
                if !original.matches_manifest(item.manifest) {
                    return Err(Conflict);
                }
                Ok(PluginSnapshot::installed(Arc::clone(item.manifest), original))
            });
            let values = snapshot.as_ref().ok().map(|saved| saved.values().clone());
            let plugin = item.plugin;
            let mut entry = item.entry(values, &desk.art);
            if entry.plugin != plugin.id.as_ref() {
                entry.plugin = plugin.id.to_string();
            }
            snapshots.insert(entry.plugin.clone(), snapshot);
            entry
        }).collect()
    });
    FreshFacts { facts, snapshots }
}

fn validate(
    manifest: &Manifest,
    expected: &PluginSnapshot,
    values: &BTreeMap<String, Value>,
    clear: &BTreeSet<String>,
) -> Result<(), PluginPatchError> {
    for key in values.keys().chain(clear) {
        let value = values.get(key);
        if value.is_some() && clear.contains(key) {
            return Err(Invalid(SettingIssue::Overlap));
        }
        let field = manifest.settings.iter().find(|s| s.key == *key)
            .ok_or(Invalid(SettingIssue::Undeclared))?;
        if field.kind == SettingKind::Password || field.extra.contains_key("secret_id") {
            return Err(Invalid(SettingIssue::Protected));
        }
        if !expected.values().contains_key(key) {
            return Err(Invalid(SettingIssue::InvalidDeclaration));
        }
        store::check_write_value(field, value)?;
    }
    Ok(())
}

pub(super) fn save(
    desk: &Desk,
    plugin: &str,
    expected: &PluginSnapshot,
    values: BTreeMap<String, Value>,
    clear: BTreeSet<String>,
) -> Result<PluginSnapshot, PluginPatchError> {
    let kernel = desk.plugin_kernel().ok_or(Unavailable)?;
    let (manifest, original) = expected.installed_parts().ok_or(Unavailable)?;
    if manifest.id != plugin {
        return Err(Conflict);
    }
    worker(async move {
        let current = kernel.settings_snapshot(plugin).await?;
        if !current.matches_manifest(manifest) || !original.matches_manifest(manifest) {
            return Err(Conflict);
        }
        validate(manifest, expected, &values, &clear)?;
        let saved = kernel.patch_settings(plugin, original, values, clear).await?;
        Ok(PluginSnapshot::installed(Arc::clone(manifest), saved))
    })?
}
