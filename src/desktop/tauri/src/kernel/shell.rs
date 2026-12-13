use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use super::{
    events::{EventSink, Target},
    settings::Settings,
    Kernel, KERNEL,
};

struct AppEvents(AppHandle);

impl EventSink for AppEvents {
    fn send(&self, target: Target, name: &str, payload: Value) {
        match target {
            Target::Window(label) => {
                let _ = self.0.emit_to(label, name, payload);
            }
            Target::PluginHost => crate::plugin_kernel::emit_to_host(name, payload),
        }
    }
}

pub(crate) fn init(app: &AppHandle) {
    let settings = crate::home_dir::fuyu_home(app.path())
        .ok()
        .and_then(|home| std::fs::read_to_string(home.join(crate::settings_file::FILE_NAME)).ok())
        .map(|text| Settings::parse(&text))
        .unwrap_or_default();
    let kernel = Kernel::new(Box::new(AppEvents(app.clone())), settings);
    let handle = app.clone();
    kernel.on_locale(move |_| {
        crate::plugin_kernel::notify_locale_changed();
        let app = handle.clone();
        let shown = handle.run_on_main_thread(move || {
            #[cfg(target_os = "macos")]
            crate::app_identity::language_changed(&app);
            crate::tray::refresh_now(&app);
        });
        if let Err(error) = shown {
            eprintln!("failed to show the new language: {error}");
        }
    });
    let _ = KERNEL.set(kernel);
}
