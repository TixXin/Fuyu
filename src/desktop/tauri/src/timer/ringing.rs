use std::{
    collections::BTreeSet,
    sync::{Mutex, PoisonError},
};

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

static RINGING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct RingingTimer {
    id: String,
    #[cfg_attr(test, ts(type = "number"))]
    duration_ms: u64,
}

fn starts_ringing(known: &mut BTreeSet<String>, timers: &[RingingTimer]) -> bool {
    let ringing: BTreeSet<String> = timers.iter().map(|timer| timer.id.clone()).collect();
    let started = !ringing.is_subset(known);
    *known = ringing;
    started
}

#[host_service("timers.ringing")]
fn host_ringing(timers: Vec<RingingTimer>, fresh: bool) {
    let started = starts_ringing(&mut RINGING.lock().unwrap_or_else(PoisonError::into_inner), &timers);
    let locale = kernel::locale();
    outlet::replace_source(TIMER_SOURCE, timers.iter().map(|timer| texts::time_up(&timer.id, timer.duration_ms, locale)).collect());
    let sound_on = builtins::config(PLUGIN_ID).get(SOUND_KEY) != Some(&Value::Bool(false));
    if fresh && started && sound_on {
        notice_services::play_complete();
    }
}

pub(super) fn acted(reminder_id: &str, action: ReminderAction) {
    if let Some(id) = reminder_id.strip_prefix(TIMER_PREFIX) {
        kernel::send(Target::PluginHost, ACTED_EVENT, json!({ "id": id, "action": action }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ringing(ids: &[&str]) -> Vec<RingingTimer> {
        ids.iter().map(|id| RingingTimer { id: (*id).to_owned(), duration_ms: 60_000 }).collect()
    }

    #[test]
    fn being_told_again_about_the_same_timer_does_not_ring_twice() {
        let mut known = BTreeSet::new();
        assert!(starts_ringing(&mut known, &ringing(&["a"])));
        assert!(!starts_ringing(&mut known, &ringing(&["a"])));
        assert!(starts_ringing(&mut known, &ringing(&["a", "b"])));
        assert!(!starts_ringing(&mut known, &ringing(&["b"])));
        assert!(!starts_ringing(&mut known, &ringing(&[])));
        assert!(starts_ringing(&mut known, &ringing(&["b"])));
    }
}
