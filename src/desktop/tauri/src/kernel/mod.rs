pub(crate) mod background;
pub(crate) mod events;
mod locale;
pub(crate) mod notice_pause;
pub(crate) mod outlet;
pub(crate) mod reminders;
pub(crate) mod settings;
pub(crate) mod shell;
pub(crate) mod ui_language;

use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex, OnceLock, PoisonError, RwLock},
};

use serde_json::{json, Value};

use events::{EventSink, Target};
pub(crate) use locale::Locale;
pub(crate) use settings::{DESKTOP_WIDGETS_KEY, SIDE_DOCKS_KEY};
use settings::{Settings, LOCALE_KEY, NOTICE_MUTES_KEY};
pub(crate) use shell::init;

pub(crate) const SETTINGS_CHANGED_EVENT: &str = "settings.changed";

type SettingsWatcher = Arc<dyn Fn(&Kernel, &Change) + Send + Sync>;
type LocaleWatcher = Arc<dyn Fn(Locale) + Send + Sync>;

pub(crate) struct Change {
    pub(crate) settings: Arc<Settings>,
    pub(crate) keys: BTreeSet<&'static str>,
}

pub(crate) struct Kernel {
    sink: Box<dyn EventSink>,
    settings: RwLock<Arc<Settings>>,
    locale: Mutex<Locale>,
    settings_watchers: RwLock<Vec<SettingsWatcher>>,
    locale_watchers: RwLock<Vec<LocaleWatcher>>,
}

static KERNEL: OnceLock<Kernel> = OnceLock::new();

impl Kernel {
    fn new(sink: Box<dyn EventSink>, settings: Settings) -> Self {
        let locale = settings.text(LOCALE_KEY).map(Locale::parse).unwrap_or_default();
        let kernel = Self {
            sink,
            settings: RwLock::new(Arc::new(settings)),
            locale: Mutex::new(locale),
            settings_watchers: RwLock::default(),
            locale_watchers: RwLock::default(),
        };
        kernel.on_settings(|kernel, change| {
            if let Some(locale) = change.settings.text(LOCALE_KEY).filter(|_| change.keys.contains(LOCALE_KEY)) {
                kernel.set_locale(Locale::parse(locale));
            }
        });
        kernel.on_settings(|_, _| outlet::refresh());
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

    fn settings(&self) -> Arc<Settings> {
        self.settings.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn locale(&self) -> Locale {
        *self.locale.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn on_settings(&self, watcher: impl Fn(&Kernel, &Change) + Send + Sync + 'static) {
        self.settings_watchers.write().unwrap_or_else(PoisonError::into_inner).push(Arc::new(watcher));
    }

    fn on_locale(&self, watcher: impl Fn(Locale) + Send + Sync + 'static) {
        self.locale_watchers.write().unwrap_or_else(PoisonError::into_inner).push(Arc::new(watcher));
    }

    fn replace_settings(&self, next: Settings) -> Option<Change> {
        let mut current = self.settings.write().unwrap_or_else(PoisonError::into_inner);
        let keys = next.changed_from(&current);
        if keys.is_empty() {
            return None;
        }
        *current = Arc::new(next);
        Some(Change { settings: current.clone(), keys })
    }

    fn announce(&self, change: &Change) {
        let watchers = self.settings_watchers.read().unwrap_or_else(PoisonError::into_inner).clone();
        for watcher in watchers {
            watcher(self, change);
        }
        self.sink.send(Target::PluginHost, SETTINGS_CHANGED_EVENT, json!({ "keys": change.keys }));
    }

    fn set_locale(&self, next: Locale) {
        {
            let mut current = self.locale.lock().unwrap_or_else(PoisonError::into_inner);
            if *current == next {
                return;
            }
            *current = next;
        }
        let watchers = self.locale_watchers.read().unwrap_or_else(PoisonError::into_inner).clone();
        for watcher in watchers {
            watcher(next);
        }
    }
}

pub(crate) fn settings() -> Arc<Settings> {
    KERNEL.get().map(Kernel::settings).unwrap_or_default()
}

pub(crate) fn locale() -> Locale {
    KERNEL.get().map(Kernel::locale).unwrap_or_default()
}

pub(crate) fn set_locale(value: &str) {
    if let Some(kernel) = KERNEL.get() {
        kernel.set_locale(Locale::parse(value));
    }
}

pub(crate) fn taskbar_lyrics_on() -> bool {
    settings().read::<background::BackgroundSettings>().wants_taskbar_lyrics()
}

pub(crate) fn plugin_notices_muted(plugin_id: &str) -> bool {
    settings().list(NOTICE_MUTES_KEY).iter().any(|muted| muted == plugin_id)
}

pub(crate) fn carry_over_incomplete_todos() -> bool {
    settings().read::<background::BackgroundSettings>().carry_over_incomplete_todos
}

pub(crate) fn settings_saved(text: &str) -> Option<Change> {
    KERNEL.get()?.replace_settings(Settings::parse(text))
}

pub(crate) fn announce(change: Option<Change>) {
    if let (Some(kernel), Some(change)) = (KERNEL.get(), change) {
        kernel.announce(&change);
    }
}

pub(crate) fn on_settings(watcher: impl Fn(&Kernel, &Change) + Send + Sync + 'static) {
    if let Some(kernel) = KERNEL.get() {
        kernel.on_settings(watcher);
    }
}

pub(crate) fn send(target: Target, name: &str, payload: Value) {
    if let Some(kernel) = KERNEL.get() {
        kernel.sink.send(target, name, payload);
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
