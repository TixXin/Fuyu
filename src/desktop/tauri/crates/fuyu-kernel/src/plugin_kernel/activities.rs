use std::{sync::Arc, time::Duration};

use plugin_base::{ServeError, Supervisor};
use serde_json::{json, Value};

use crate::{builtins, local_api::activities};

const PRESS_TIMEOUT: Duration = Duration::from_secs(3);
const MESSAGES: &str = "messages";

fn failure((code, message): (&'static str, String)) -> ServeError {
    ServeError::new(code, message)
}

fn messages_on() -> Result<(), ServeError> {
    if builtins::is_enabled(MESSAGES) {
        Ok(())
    } else {
        Err(ServeError::new("not-ready", "Messages are switched off in Fuyu, so activities have nowhere to show."))
    }
}

pub fn pressed(plugin_host: impl FnOnce() -> Option<Arc<Supervisor>> + Send + 'static, plugin: &str, id: &str, button: &str) {
    let params = json!({ "plugin": plugin, "id": id, "button": button });
    let _ = std::thread::Builder::new().name("plugin-activity-pressed".into()).spawn(move || {
        let Some(supervisor) = plugin_host() else {
            return;
        };
        if let Err(error) = supervisor.call("activityPressed", params, PRESS_TIMEOUT) {
            eprintln!("[plugins-v3] could not hand an activity button press to the plugin host: {error}");
        }
    });
}

pub fn put(plugin: &str, id: &str, activity: &Value) -> Result<Value, ServeError> {
    messages_on()?;
    activities::plugin_put(plugin, id, activity).map_err(failure)
}

pub fn remove(plugin: &str, id: &str) -> Result<Value, ServeError> {
    activities::plugin_remove(plugin, id).map_err(failure)
}
