use plugin_base::{host_service, ServeError};

const METHOD: &str = "settings.openPlugin";

#[host_service("settings.openPlugin")]
fn open_plugin_settings(plugin: String) -> Result<(), ServeError> {
    if plugin.trim().is_empty() {
        return Err(ServeError::bad_params(METHOD, "plugin must not be empty"));
    }
    let app = crate::kernel::shell::app_handle().ok_or_else(|| ServeError::new("not-ready", "Fuyu is still starting."))?;
    super::open_plugin(app, &plugin).map_err(|message| ServeError::new("failed", message))
}
