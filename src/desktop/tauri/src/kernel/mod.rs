pub(crate) mod background;
pub(crate) mod events;
mod locale;
pub(crate) mod notice_pause;
pub(crate) mod outlet;
pub(crate) mod reminders;
pub(crate) mod settings;
pub(crate) mod shell;
pub(crate) mod system_table;
pub(crate) mod ui_language;

use std::sync::Arc;

use serde_json::Value;

use events::{EventSink, Target};
pub(crate) use locale::Locale;
pub(crate) use settings::{Change, SettingsHub as Kernel, DESKTOP_WIDGETS_KEY, SIDE_DOCKS_KEY};
use settings::{Settings, NOTICE_MUTES_KEY};
pub(crate) use shell::init;

pub(super) fn create_shell_kernel(sink: Arc<dyn EventSink>, initial: Settings) -> Arc<Kernel> {
    let kernel = Arc::new(Kernel::new(sink, initial));
    kernel.on_settings(|_, _| crate::timer::refresh());
    kernel.on_settings(|_, change| crate::todos::settings_changed(&change.keys));
    kernel.on_settings(|_, change| crate::agent_status::settings_changed(&change.keys));
    kernel.on_settings(|_, change| crate::system::update_background::settings_changed(&change.keys));
    kernel.on_settings(|_, change| crate::messages_plugin::settings_changed(&change.keys));
    kernel.on_settings(|_, change| crate::translation::settings_changed(&change.keys));
    kernel.on_settings(|_, change| crate::island::shortcuts::settings_changed(&change.keys));
    kernel.on_settings(|_, change| crate::screenshot::settings_changed(&change.keys));
    kernel.on_settings(|_, change| crate::voice_input::settings_changed(&change.keys));
    kernel.on_settings(|_, change| {
        if change.keys.contains(crate::shell_integration::SHELL_INTEGRATION_KEY) {
            crate::shell_integration::sync_from_settings();
        }
    });
    kernel.on_settings(|_, _| crate::system_levels::sync_native_osd());
    kernel
}

pub(crate) fn settings() -> Arc<Settings> {
    settings::try_global().map(|kernel| kernel.settings()).unwrap_or_default()
}

pub(crate) fn locale() -> Locale {
    settings::try_global().map(|kernel| kernel.locale()).unwrap_or_default()
}

pub(crate) fn set_locale(value: &str) {
    if let Some(kernel) = settings::try_global() {
        kernel.set_locale(Locale::parse(value));
    }
}

pub(crate) fn taskbar_lyrics_on() -> bool {
    settings().read::<background::BackgroundSettings>().wants_taskbar_lyrics()
}

pub(crate) fn plugin_notices_muted(plugin_id: &str) -> bool {
    settings().list(NOTICE_MUTES_KEY).iter().any(|muted| muted == plugin_id)
}

#[allow(dead_code)]
pub(crate) fn carry_over_incomplete_todos() -> bool {
    settings().read::<background::BackgroundSettings>().carry_over_incomplete_todos
}

pub(crate) fn settings_saved(text: &str) -> Option<Change> {
    settings::try_global()?.replace_settings(Settings::parse(text))
}

pub(crate) fn announce(change: Option<Change>) {
    if let (Some(kernel), Some(change)) = (settings::try_global(), change) {
        kernel.announce(&change);
    }
}

pub(crate) fn on_settings(watcher: impl Fn(&Kernel, &Change) + Send + Sync + 'static) {
    if let Some(kernel) = settings::try_global() {
        kernel.on_settings(watcher);
    }
}

pub(crate) fn send(target: Target, name: &str, payload: Value) {
    if let Some(kernel) = settings::try_global() {
        kernel.send(target, name, payload);
    }
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::kernel::shell::get_island_reminders,
            crate::kernel::shell::push_island_reminder,
            crate::kernel::shell::act_on_island_reminder,
            crate::kernel::shell::set_notice_pause,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests;
