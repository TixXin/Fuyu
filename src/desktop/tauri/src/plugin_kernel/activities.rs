use fuyu_kernel::{local_api::activities, plugin_kernel::activities as kernel};
use plugin_base::{host_service, ServeError};
use serde_json::{json, Value};

#[host_service("pluginKernel.activityPut")]
pub(crate) fn activity_put(plugin: String, id: String, activity: Value) -> Result<Value, ServeError> {
    kernel::put(&plugin, &id, &activity)
}

#[host_service("pluginKernel.activityRemove")]
pub(crate) fn activity_remove(plugin: String, id: String) -> Result<Value, ServeError> {
    kernel::remove(&plugin, &id)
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
