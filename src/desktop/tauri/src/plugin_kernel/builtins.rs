use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use fuyu_kernel::builtins::recovery::{FoundSwitch, Reading};
use plugin_base::host_service;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter};

#[allow(unused_imports)]
pub(crate) use fuyu_kernel::builtins::{
    catalog, config, configure, is_enabled, is_feature_enabled, list, parse_catalog, read_config, read_disabled,
    register, rewrite, switch, write_config, write_switch, Action, Background, Builtin, BuiltinPlugin, Kind, Step,
    CHANGED_EVENT, DIR, FILE,
};

use crate::user_error::UserError;

fn fuyu_home(app: &AppHandle) -> Option<PathBuf> {
    match crate::home_dir::fuyu_home(tauri::Manager::path(app)) {
        Ok(home) => Some(home),
        Err(error) => {
            eprintln!("[plugins-v3] could not find the data folder, so built-in plugin switches are not saved: {error}");
            None
        }
    }
}

pub(crate) fn init(app: &AppHandle) {
    let home = fuyu_home(app);
    let file = home.as_deref().map(|home| home.join(DIR).join(FILE));
    if let (Some(home), Some(file)) = (home.as_deref(), file.as_deref()) {
        super::v2_builtins::migrate(home, file);
        let _ = super::v2_migration::migrate_and_scan(home);
    }
    let handle = app.clone();
    fuyu_kernel::builtins::init_from_file(
        file,
        Some(Arc::new(move |plugins| {
            let _ = handle.emit(CHANGED_EVENT, plugins);
            crate::settings_file::switches_changed(&handle);
        })),
    );
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HostBuiltinSwitch {
    enabled: bool,
    config: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HostBuiltinSwitches {
    stale: bool,
    switches: BTreeMap<String, HostBuiltinSwitch>,
}

#[host_service("builtins.follow")]
fn host_follow(content: String, intact: bool, certain: bool, found: BTreeMap<String, FoundSwitch>) -> HostBuiltinSwitches {
    let followed = fuyu_kernel::builtins::follow(&content, Reading { intact, certain, found });
    let switches = followed.switches.into_iter().map(|(id, switch)| (id, HostBuiltinSwitch { enabled: switch.enabled, config: switch.config.into_iter().collect() })).collect();
    HostBuiltinSwitches { stale: followed.stale, switches }
}

#[host_service("builtins.migrationSync")]
fn host_migration_sync() -> bool {
    fuyu_kernel::builtins::sync_migration()
}

pub(crate) fn current() -> Vec<BuiltinPlugin> {
    match crate::todos::try_kernel() {
        Some(kernel) => kernel.foundation().get_builtin_plugins(),
        None => list(),
    }
}

pub(crate) fn visible_to(label: &str, mut plugins: Vec<BuiltinPlugin>) -> Vec<BuiltinPlugin> {
    if super::window_ipc::is_plugin_window(label) {
        for plugin in &mut plugins {
            plugin.background.clear();
            plugin.config.clear();
        }
    }
    plugins
}

#[tauri::command]
pub(crate) fn get_builtin_plugins(window: tauri::WebviewWindow) -> Vec<BuiltinPlugin> {
    visible_to(window.label(), current())
}

#[tauri::command]
pub(crate) async fn set_builtin_plugin_enabled(id: String, enabled: bool) -> Result<Vec<BuiltinPlugin>, UserError> {
    tauri::async_runtime::spawn_blocking(move || match crate::todos::try_kernel() {
        Some(kernel) => kernel.foundation().set_builtin_plugin_enabled(&id, enabled),
        None => switch(&id, enabled),
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn set_builtin_plugin_config(
    window: tauri::WebviewWindow,
    id: String,
    key: String,
    value: Option<Value>,
) -> Result<Vec<BuiltinPlugin>, UserError> {
    fuyu_kernel::local_api::plugin_tools::authorize_choice(window.label(), &id, &key)?;
    tauri::async_runtime::spawn_blocking(move || match crate::todos::try_kernel() {
        Some(kernel) => kernel.foundation().set_builtin_plugin_config(&id, &key, value),
        None => configure(&id, &key, value),
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod catalog_smoke {
    use super::parse_catalog;

    const CATALOG: &str = include_str!("../../../ui/features/builtins.json");

    #[test]
    fn shipped_catalog_parses_for_plugin_kernel() {
        assert!(!parse_catalog(CATALOG).unwrap().is_empty());
    }
}
