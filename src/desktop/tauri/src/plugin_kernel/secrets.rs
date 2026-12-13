use std::path::{Path, PathBuf};

use plugin_base::{host_service, ServeError};

pub(crate) use fuyu_kernel::plugin_kernel::secrets::{
    clear_in, get_in, list_in, names_by_plugin, remove_in, service_of, set_in, PluginSecretNames,
    PluginSecretValue, SystemVault, Vault,
};

pub(super) fn ensure_service_mapper() {
    fuyu_kernel::plugin_kernel::secrets::set_service_mapper(crate::dev_lane::service);
}

fn home() -> Result<PathBuf, ServeError> {
    super::PLUGINS_DIR
        .get()
        .and_then(|dir| dir.parent())
        .map(Path::to_path_buf)
        .ok_or_else(|| ServeError::new("unavailable", "the plugin kernel is not running"))
}

#[host_service("pluginKernel.secretList")]
pub(crate) fn secret_list(plugin: String) -> Result<PluginSecretNames, ServeError> {
    ensure_service_mapper();
    list_in(&home()?, &plugin)
}

#[host_service("pluginKernel.secretGet")]
pub(crate) fn secret_get(plugin: String, name: String) -> Result<PluginSecretValue, ServeError> {
    ensure_service_mapper();
    get_in(&SystemVault, &plugin, &name)
}

#[host_service("pluginKernel.secretSet")]
pub(crate) fn secret_set(plugin: String, name: String, value: String) -> Result<PluginSecretNames, ServeError> {
    ensure_service_mapper();
    set_in(&home()?, &SystemVault, &plugin, &name, &value)
}

#[host_service("pluginKernel.secretRemove")]
pub(crate) fn secret_remove(plugin: String, name: String) -> Result<PluginSecretNames, ServeError> {
    ensure_service_mapper();
    remove_in(&home()?, &SystemVault, &plugin, &name)
}

#[host_service("pluginKernel.secretClear")]
pub(crate) fn secret_clear(plugin: String) -> Result<PluginSecretNames, ServeError> {
    ensure_service_mapper();
    clear_in(&home()?, &SystemVault, &plugin)
}
