use std::path::{Path, PathBuf};

use plugin_base::{host_service, ServeError};

pub(crate) use fuyu_kernel::plugin_kernel::secrets::{
    clear_migrated_in, get_migrated_in, list_migrated_in, remove_migrated_in, set_in,
    PluginSecretNames, PluginSecretValue, SystemVault,
};

pub(super) fn ensure_service_mapper() {
    fuyu_kernel::plugin_kernel::secrets::set_service_mapper(crate::dev_lane::service);
}

fn plugins_dir() -> Result<PathBuf, ServeError> {
    super::PLUGINS_DIR
        .get()
        .cloned()
        .ok_or_else(|| ServeError::new("unavailable", "the plugin kernel is not running"))
}

fn home() -> Result<PathBuf, ServeError> {
    plugins_dir()?
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| ServeError::new("unavailable", "the plugin kernel is not running"))
}

#[host_service("pluginKernel.secretList")]
pub(crate) fn secret_list(plugin: String) -> Result<PluginSecretNames, ServeError> {
    ensure_service_mapper();
    list_migrated_in(&home()?, &plugins_dir()?, &plugin)
}

#[host_service("pluginKernel.secretGet")]
pub(crate) fn secret_get(plugin: String, name: String) -> Result<PluginSecretValue, ServeError> {
    ensure_service_mapper();
    get_migrated_in(&home()?, &plugins_dir()?, &SystemVault, &plugin, &name)
}

#[host_service("pluginKernel.secretSet")]
pub(crate) fn secret_set(plugin: String, name: String, value: String) -> Result<PluginSecretNames, ServeError> {
    ensure_service_mapper();
    set_in(&home()?, &SystemVault, &plugin, &name, &value)
}

#[host_service("pluginKernel.secretRemove")]
pub(crate) fn secret_remove(plugin: String, name: String) -> Result<PluginSecretNames, ServeError> {
    ensure_service_mapper();
    remove_migrated_in(&home()?, &plugins_dir()?, &SystemVault, &plugin, &name)
}

#[host_service("pluginKernel.secretClear")]
pub(crate) fn secret_clear(plugin: String) -> Result<PluginSecretNames, ServeError> {
    ensure_service_mapper();
    clear_migrated_in(&home()?, &plugins_dir()?, &SystemVault, &plugin)
}
