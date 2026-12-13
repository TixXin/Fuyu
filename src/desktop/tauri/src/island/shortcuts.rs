use std::{
    collections::BTreeSet,
    sync::{Mutex, PoisonError},
};

use tauri::AppHandle;

use super::{expand_shortcut, layer};
use crate::kernel::{background::BackgroundSettings, settings::Stored};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Wanted {
    expand: Option<String>,
    layer: Option<String>,
}

static APPLIED: Mutex<Option<Wanted>> = Mutex::new(None);

fn chosen(shortcut: &str) -> Option<String> {
    let shortcut = shortcut.trim();
    (!shortcut.is_empty()).then(|| shortcut.to_owned())
}

fn wanted(settings: &BackgroundSettings) -> Wanted {
    Wanted {
        expand: chosen(&settings.island_expand_shortcut),
        layer: chosen(&settings.island_layer_shortcut).filter(|_| settings.island_layer_shortcut_chosen),
    }
}

pub(super) fn sync(app: &AppHandle) {
    let next = wanted(&crate::kernel::settings().read());
    let before = APPLIED.lock().unwrap_or_else(PoisonError::into_inner).replace(next.clone()).unwrap_or_default();
    if before.expand != next.expand {
        if let Err(error) = expand_shortcut::set_shortcut(app, next.expand) {
            eprintln!("could not set the shortcut that expands the island: {error}");
        }
    }
    if before.layer != next.layer {
        if let Err(error) = layer::set_shortcut(app, next.layer) {
            eprintln!("could not set the shortcut that moves the island between layers: {error}");
        }
    }
}

pub(crate) fn settings_changed(keys: &BTreeSet<&'static str>) {
    if let Some(app) = crate::kernel::shell::app_handle().filter(|_| keys.contains(BackgroundSettings::KEY)) {
        sync(app);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::{wanted, Wanted};
    use crate::kernel::{background::BackgroundSettings, settings::{Settings, Stored}};

    fn wanted_by(saved: &Value) -> Wanted {
        let file = json!({ "app": "fuyu", "version": 1, "keys": { BackgroundSettings::KEY: saved.to_string() } });
        wanted(&Settings::parse(&file.to_string()).read())
    }

    #[test]
    fn nothing_is_registered_until_a_shortcut_is_chosen() {
        assert_eq!(wanted_by(&json!({})), Wanted::default());
        assert_eq!(wanted_by(&json!({ "islandExpandShortcut": "  " })), Wanted::default());
    }

    #[test]
    fn the_layer_shortcut_an_old_version_filled_in_by_itself_is_left_out() {
        let old = wanted_by(&json!({ "islandExpandShortcut": " Ctrl+Alt+Space ", "islandLayerShortcut": "Alt+I" }));
        assert_eq!(old, Wanted { expand: Some("Ctrl+Alt+Space".into()), layer: None });
        let picked = wanted_by(&json!({ "islandLayerShortcut": "Alt+I", "islandLayerShortcutChosen": true }));
        assert_eq!(picked.layer.as_deref(), Some("Alt+I"));
    }
}
