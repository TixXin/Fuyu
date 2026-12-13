use plugin_base::{host_service, ServeError};
use serde::{Deserialize, Serialize};

use super::notifications::{is_muted, require_plugin_id, within_rate};
use crate::kernel::{
    self, outlet,
    reminders::{Reminder, ReminderIcon},
};

const COMPLETE: &[u8] = include_bytes!("../../../ui/assets/sounds/thumb-piano/complete.wav");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) enum ReminderRoute {
    Island,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HostReminderPushed {
    route: ReminderRoute,
    shown: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HostReminder {
    id: String,
    source: String,
    icon: String,
    title: String,
    detail: Option<String>,
    snoozable: Option<bool>,
}

fn reminder_of(plugin_id: &str, reminder: HostReminder) -> Result<Reminder, ServeError> {
    let icon = ReminderIcon::parse(&reminder.icon).ok_or_else(|| ServeError::new("bad-params", "The reminder icon is not known."))?;
    if reminder.id.is_empty() || reminder.title.trim().is_empty() {
        return Err(ServeError::new("bad-params", "A reminder needs an id and a title."));
    }
    Ok(Reminder {
        id: format!("plugin:{plugin_id}:{}", reminder.id),
        source: reminder.source,
        icon,
        title: reminder.title,
        detail: reminder.detail,
        snoozable: reminder.snoozable == Some(true),
        completable: false,
        owner_snoozes: false,
    })
}

#[host_service("reminders.push")]
fn host_push(plugin_id: String, reminder: HostReminder) -> Result<HostReminderPushed, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let reminder = reminder_of(plugin_id, reminder)?;
    if kernel::shell::island_open() {
        return Ok(HostReminderPushed { route: ReminderRoute::Island, shown: false });
    }
    if is_muted(plugin_id) || kernel::plugin_notices_muted(plugin_id) {
        return Ok(HostReminderPushed { route: ReminderRoute::System, shown: false });
    }
    if !within_rate(plugin_id) {
        return Err(ServeError::new("rate-limited", "Too many notifications from this plugin in the last minute."));
    }
    outlet::push(reminder);
    Ok(HostReminderPushed { route: ReminderRoute::System, shown: true })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HostSoundPlayed {
    played: bool,
}

pub(crate) fn play_complete() {
    if outlet::paused() {
        return;
    }
    if let Err(error) = crate::platform::sound::play(COMPLETE) {
        eprintln!("could not play the sound: {error}");
    }
}

#[host_service("sounds.play")]
fn host_play_sound(name: String) -> Result<HostSoundPlayed, ServeError> {
    let wav = match name.as_str() {
        "complete" => COMPLETE,
        _ => return Err(ServeError::new("bad-params", "The sound is not known.")),
    };
    if outlet::paused() {
        return Ok(HostSoundPlayed { played: false });
    }
    crate::platform::sound::play(wav).map_err(|message| ServeError::new("failed", message))?;
    Ok(HostSoundPlayed { played: true })
}

#[cfg(test)]
mod tests {
    use super::{reminder_of, HostReminder, COMPLETE};

    fn reminder(id: &str, icon: &str, snoozable: Option<bool>) -> HostReminder {
        HostReminder { id: id.into(), source: "demo".into(), icon: icon.into(), title: "Stand up".into(), detail: None, snoozable }
    }

    #[test]
    fn reminders_of_two_plugins_do_not_replace_each_other() {
        let one = reminder_of("one", reminder("r", "stand", Some(true))).unwrap();
        let two = reminder_of("two", reminder("r", "stand", None)).unwrap();
        assert_ne!(one.id, two.id);
        assert!(one.snoozable && !two.snoozable);
        assert!(reminder_of("one", reminder("r", "rocket", None)).is_err());
        assert!(reminder_of("one", reminder("", "stand", None)).is_err());
    }

    #[test]
    fn the_bundled_sound_is_a_wave_file() {
        assert_eq!((&COMPLETE[..4], &COMPLETE[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
    }
}
