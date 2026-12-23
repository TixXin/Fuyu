use std::{collections::BTreeSet, thread};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::AppHandle;

use super::{
    delay, history, history_text, hotkeys, output, pin_store,
    shortcuts::{ShortcutAction, ShortcutConfig},
};
use crate::kernel::settings::{Stored, SCREENSHOT_SETTINGS_KEY};

const MAX_SHORTCUT_CHARS: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Preferences {
    shortcuts: Map<String, Value>,
    print_screen: bool,
    delay_seconds: u8,
    history_days: u32,
    history_text: bool,
    restore_pins: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self { shortcuts: Map::new(), print_screen: false, delay_seconds: 3, history_days: 7, history_text: true, restore_pins: true }
    }
}

impl Stored for Preferences {
    const KEY: &'static str = SCREENSHOT_SETTINGS_KEY;
}

fn shortcut_of(saved: Option<&Value>, fallback: &str) -> String {
    let saved = saved.and_then(Value::as_str).map(str::trim).filter(|shortcut| shortcut.encode_utf16().count() <= MAX_SHORTCUT_CHARS);
    saved.unwrap_or(fallback).to_owned()
}

impl Preferences {
    fn shortcuts(&self) -> Vec<ShortcutConfig> {
        ShortcutAction::WITH_DEFAULTS
            .into_iter()
            .map(|(action, name, fallback)| ShortcutConfig { action, shortcut: shortcut_of(self.shortcuts.get(name), fallback) })
            .collect()
    }
}

fn current() -> Preferences {
    crate::kernel::settings().read()
}

fn apply_kept_values(preferences: &Preferences) {
    delay::set_default_seconds(preferences.delay_seconds);
    history_text::set_enabled(preferences.history_text);
    history::set_keep_days(preferences.history_days);
}

pub(super) fn init(app: &AppHandle) {
    apply_kept_values(&current());
    output::prune_at_start(app);
}

pub(super) fn plugin_started(app: &AppHandle) {
    let preferences = current();
    hotkeys::configure(preferences.shortcuts(), preferences.print_screen);
    remember_pins(app, &preferences);
}

fn remember_pins(app: &AppHandle, preferences: &Preferences) {
    let (app, enabled, asked_in) = (app.clone(), preferences.restore_pins, pin_store::turn());
    let spawned = thread::Builder::new().name("screenshot-pins".into()).spawn(move || {
        crate::startup_trace::wait_for_first_frame_or_timeout();
        pin_store::set_enabled(&app, enabled, asked_in);
    });
    if let Err(error) = spawned {
        eprintln!("could not set up restoring the pins: {error}");
    }
}

pub(super) fn changed(app: &AppHandle, keys: &BTreeSet<&'static str>) {
    if !keys.contains(SCREENSHOT_SETTINGS_KEY) {
        return;
    }
    let preferences = current();
    apply_kept_values(&preferences);
    output::prune_at_start(app);
    hotkeys::configure(preferences.shortcuts(), preferences.print_screen);
    if hotkeys::running() || !preferences.restore_pins {
        remember_pins(app, &preferences);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Preferences, ShortcutAction, SCREENSHOT_SETTINGS_KEY};
    use crate::kernel::settings::Settings;

    fn read(value: serde_json::Value) -> Preferences {
        let file = json!({ "app": "fuyu", "version": 1, "keys": { SCREENSHOT_SETTINGS_KEY: value.to_string() } });
        Settings::parse(&file.to_string()).read()
    }

    fn shortcut(preferences: &Preferences, action: ShortcutAction) -> String {
        preferences.shortcuts().into_iter().find(|entry| entry.action == action).map(|entry| entry.shortcut).unwrap()
    }

    #[test]
    fn an_untouched_install_gets_the_shortcuts_the_page_would_set() {
        let set: Vec<String> = Preferences::default().shortcuts().into_iter().map(|entry| entry.shortcut).filter(|shortcut| !shortcut.is_empty()).collect();
        assert_eq!(set, (1..=7).map(|digit| format!("Ctrl+Shift+{digit}")).collect::<Vec<_>>());
    }

    #[test]
    fn saved_shortcuts_win_and_an_emptied_one_stays_off() {
        let read = read(json!({ "shortcuts": { "region": " Alt+A ", "copy": "", "text": 4, "last": "Alt+L", "long": "x".repeat(65) }, "printScreen": true, "historyDays": 90 }));
        assert_eq!(shortcut(&read, ShortcutAction::Region), "Alt+A");
        assert_eq!(shortcut(&read, ShortcutAction::Copy), "");
        assert_eq!(shortcut(&read, ShortcutAction::Text), "Ctrl+Shift+3");
        assert_eq!(shortcut(&read, ShortcutAction::Long), "Ctrl+Shift+5");
        assert_eq!(shortcut(&read, ShortcutAction::Last), "Alt+L");
        assert!(read.print_screen);
        assert_eq!(read.history_days, 90);
        assert!(read.restore_pins && read.history_text);
    }

    #[test]
    fn one_damaged_field_does_not_take_the_others_with_it() {
        let read = read(json!({ "shortcuts": [], "restorePins": false, "delaySeconds": "soon" }));
        assert_eq!(shortcut(&read, ShortcutAction::Region), "Ctrl+Shift+1");
        assert!(!read.restore_pins);
        assert_eq!(read.delay_seconds, 3);
    }
}
