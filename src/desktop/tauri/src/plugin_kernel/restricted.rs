use fuyu_kernel::plugin_kernel::restricted as core;

use super::{builtins, builtins_file};
use crate::user_error::UserError;

#[tauri::command]
pub(crate) async fn set_plugin_trusted(window: tauri::WebviewWindow, id: String, trusted: bool) -> Result<(), UserError> {
    core::require_settings_window(window.label())?;
    let dir = super::PLUGINS_DIR.get().ok_or_else(|| UserError::new("pluginsV3.trust", "The plugin host is not running, so Fuyu cannot change whether this plugin is trusted.").arg("id", id.as_str()))?;
    let file = dir.join(super::CONFIG);
    builtins::rewrite(&file, |detail| UserError::new("pluginsV3.trust", "Fuyu could not change whether this plugin is trusted.").arg("id", id.as_str()).detail(detail), |text| builtins_file::set_trusted(text, &id, trusted))
}

#[cfg(test)]
#[path = "restricted_tests.rs"]
mod tests;
