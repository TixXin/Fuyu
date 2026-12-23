use fuyu_kernel::timer::standby::{RingingTimer, StandbyRecord, StandbyTimer};
use plugin_base::host_service;
use serde_json::json;

use super::{background, texts::TIMER_PREFIX};
use crate::kernel::{self, events::Target, reminders::ReminderAction};

const ACTED_EVENT: &str = "timers.acted";

#[host_service("timers.ringing")]
fn host_ringing(timers: Vec<RingingTimer>, fresh: bool) {
    background::timers().service.countdown_plugin_rings(timers, fresh);
}

#[host_service("timers.standby")]
fn host_standby(timers: Vec<StandbyTimer>, merged: Vec<String>) -> Vec<StandbyRecord> {
    background::timers().service.countdown_plugin_checked_in(timers, &merged)
}

pub(super) fn acted(reminder_id: &str, action: ReminderAction) {
    let Some(id) = reminder_id.strip_prefix(TIMER_PREFIX) else { return };
    if !background::timers().service.countdown_acted(reminder_id, action) {
        kernel::send(Target::PluginHost, ACTED_EVENT, json!({ "id": id, "action": action }));
    }
}
