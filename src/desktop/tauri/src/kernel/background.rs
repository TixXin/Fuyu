pub(crate) use fuyu_kernel::background::*;

#[plugin_base::host_service("settings.background")]
fn background_settings() -> BackgroundSettings {
    match crate::todos::try_kernel() {
        Some(kernel) => kernel.foundation().background_settings(),
        None => super::settings().read(),
    }
}
