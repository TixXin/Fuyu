use plugin_base::{host_service, ServeError};
use serde_json::{json, Value};

use crate::tray_menu::cards;

fn failure(message: String) -> ServeError {
    ServeError::new("bad-params", message)
}

fn refresh() {
    if let Some(app) = super::APP.get() {
        crate::tray_menu::push_state(app);
    }
}

#[host_service("pluginKernel.trayCardSet")]
pub(crate) fn tray_card_set(plugin: String, name: String, card: Value) -> Result<Value, ServeError> {
    let changed = if super::view_ir::is_view_document(&card) {
        let doc = serde_json::from_value(card).map_err(|error| failure(format!("Invalid fuyu-view/v1 tray card: {error}")))?;
        cards::set_view(&plugin, &name, doc, &super::current_locale()).map_err(|message| ServeError::new("limit", message))?
    } else {
        let body = serde_json::from_value(card).map_err(|error| failure(format!("The tray card is not a fuyu-view/v1 document or a status, list or controls card: {error}")))?;
        cards::set(&plugin, &name, body).map_err(|message| ServeError::new("limit", message))?
    };
    if changed {
        refresh();
    }
    Ok(json!({ "changed": changed }))
}

#[host_service("pluginKernel.trayCardClear")]
pub(crate) fn tray_card_clear(plugin: String) -> Value {
    let changed = cards::clear(Some(&plugin));
    if changed {
        refresh();
    }
    json!({ "changed": changed })
}

pub(crate) fn clear_all() {
    if cards::clear(None) {
        refresh();
    }
}
