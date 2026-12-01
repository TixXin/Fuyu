use plugin_base::{host_service, ServeError};
use serde_json::{json, Value};
use std::time::Duration;

use crate::local_api::activities;

const PRESS_TIMEOUT: Duration = Duration::from_secs(3);
const MESSAGES: &str = "messages";

fn failure((code, message): (&'static str, String)) -> ServeError {
    ServeError::new(code, message)
}

fn messages_on() -> Result<(), ServeError> {
    if super::builtins::is_enabled(MESSAGES) {
        Ok(())
    } else {
        Err(ServeError::new("not-ready", "Messages are switched off in Fuyu, so activities have nowhere to show."))
    }
}

pub(crate) fn pressed(plugin: &str, id: &str, button: &str) {
    let params = json!({ "plugin": plugin, "id": id, "button": button });
    let _ = std::thread::Builder::new().name("plugin-activity-pressed".into()).spawn(move || {
        let Some(supervisor) = super::supervisor().filter(|supervisor| super::ready_generation(supervisor).is_some()) else {
            return;
        };
        if let Err(error) = supervisor.call("activityPressed", params, PRESS_TIMEOUT) {
            eprintln!("[plugins-v3] could not hand an activity button press to the plugin host: {error}");
        }
    });
}

#[host_service("pluginKernel.activityPut")]
pub(crate) fn activity_put(plugin: String, id: String, activity: Value) -> Result<Value, ServeError> {
    messages_on()?;
    activities::plugin_put(&plugin, &id, &activity).map_err(failure)
}

#[host_service("pluginKernel.activityRemove")]
pub(crate) fn activity_remove(plugin: String, id: String) -> Result<Value, ServeError> {
    activities::plugin_remove(&plugin, &id).map_err(failure)
}

#[host_service("pluginKernel.activityList")]
pub(crate) fn activity_list(plugin: String) -> Value {
    activities::plugin_list(&plugin)
}

#[host_service("pluginKernel.activityClear")]
pub(crate) fn activity_clear(plugin: String) -> Value {
    activities::clear_plugin(Some(&plugin));
    json!({ "cleared": true })
}
