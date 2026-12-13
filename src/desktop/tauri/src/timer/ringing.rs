use plugin_base::host_service;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    texts::{self, TIMER_PREFIX, TIMER_SOURCE},
    PLUGIN_ID,
};
use crate::{
    kernel::{self, events::Target, outlet, reminders::ReminderAction},
    plugin_kernel::{builtins, notice_services},
};

const ACTED_EVENT: &str = "timers.acted";
const SOUND_KEY: &str = "sound";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct RingingTimer {
    id: String,
    #[cfg_attr(test, ts(type = "number"))]
    duration_ms: u64,
}

#[host_service("timers.ringing")]
fn host_ringing(timers: Vec<RingingTimer>, fresh: bool) {
    let locale = kernel::locale();
    outlet::replace_source(TIMER_SOURCE, timers.iter().map(|timer| texts::time_up(&timer.id, timer.duration_ms, locale)).collect());
    let sound_on = builtins::config(PLUGIN_ID).get(SOUND_KEY) != Some(&Value::Bool(false));
    if fresh && sound_on {
        notice_services::play_complete();
    }
}

pub(super) fn acted(reminder_id: &str, action: ReminderAction) {
    if let Some(id) = reminder_id.strip_prefix(TIMER_PREFIX) {
        kernel::send(Target::PluginHost, ACTED_EVENT, json!({ "id": id, "action": action }));
    }
}
