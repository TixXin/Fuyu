pub(crate) use fuyu_kernel::background::*;

#[plugin_base::host_service("settings.background")]
fn background_settings() -> BackgroundSettings {
    super::settings().read()
}
