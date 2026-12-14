use plugin_base::{host_service, ServeError};
use serde::{Deserialize, Serialize};

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_kernel::plugin_kernel::message_notices::{named_title, Click, Cover, MessageNotice, SentNotices, ACTION_EVENT};

use super::{
    notifications::{self, is_muted, require_plugin_id, within_rate},
    system_control_grants::unix_millis,
};
use crate::{
    island::entry::{self, Reveal},
    kernel::{
        self,
        outlet::{self, Passing},
        reminders::{Reminder, ReminderIcon},
    },
};

const PLUGIN_PAGE_EVENT: &str = "island-open-plugin-page";
static SENT: Mutex<SentNotices> = Mutex::new(SentNotices::new());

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

fn reminder_of(plugin_id: &str, plugin_name: Option<&str>, reminder: HostReminder) -> Result<Reminder, ServeError> {
    let icon = ReminderIcon::parse(&reminder.icon).ok_or_else(|| ServeError::new("bad-params", "The reminder icon is not known."))?;
    if reminder.id.is_empty() || reminder.title.trim().is_empty() {
        return Err(ServeError::new("bad-params", "A reminder needs an id and a title."));
    }
    Ok(Reminder {
        id: format!("plugin:{plugin_id}:{}", reminder.id),
        source: reminder.source,
        icon,
        title: named_title(plugin_name, &reminder.title),
        detail: reminder.detail,
        snoozable: reminder.snoozable == Some(true),
        completable: false,
        owner_snoozes: false,
    })
}

fn sent() -> MutexGuard<'static, SentNotices> {
    SENT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn muted(plugin_id: &str) -> bool {
    is_muted(plugin_id) || kernel::plugin_notices_muted(plugin_id)
}

#[host_service("reminders.push")]
fn host_push(plugin_id: String, reminder: HostReminder, plugin_name: Option<String>) -> Result<HostReminderPushed, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let reminder = reminder_of(plugin_id, plugin_name.as_deref(), reminder)?;
    if kernel::shell::island_open() {
        return Ok(HostReminderPushed { route: ReminderRoute::Island, shown: false });
    }
    if muted(plugin_id) {
        return Ok(HostReminderPushed { route: ReminderRoute::System, shown: false });
    }
    if !within_rate(plugin_id) {
        return Err(ServeError::new("rate-limited", "Too many notifications from this plugin in the last minute."));
    }
    outlet::push(reminder);
    Ok(HostReminderPushed { route: ReminderRoute::System, shown: true })
}

fn pushed(route: ReminderRoute, shown: bool) -> Result<HostReminderPushed, ServeError> {
    Ok(HostReminderPushed { route, shown })
}

#[host_service("messages.notify")]
fn host_message(plugin_id: String, plugin_name: Option<String>, notice: MessageNotice) -> Result<HostReminderPushed, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    if notice.title.trim().is_empty() {
        return Err(ServeError::new("bad-params", "A notice needs a title."));
    }
    let passing = notice.route(outlet::passing(kernel::shell::world()));
    if passing == Passing::Island {
        return pushed(ReminderRoute::Island, false);
    }
    if passing == Passing::Held || muted(plugin_id) || muted(&notice.sender) || !within_rate(plugin_id) {
        return pushed(ReminderRoute::System, false);
    }
    let (locked, hide_content) = crate::messages_plugin::lock_screen_cover();
    let toast = sent().compose(plugin_id, plugin_name.as_deref(), notice, Cover { locked, hide_content }, kernel::locale(), unix_millis());
    let shown = notifications::show_notice(toast).map_err(|message| ServeError::new("failed", message))?;
    pushed(ReminderRoute::System, shown)
}

pub(crate) fn notice_clicked(id: &str, action: Option<&str>) -> bool {
    let Some(click) = sent().click(id, action) else { return false };
    match click {
        Click::OpenPage { plugin_id } => {
            let opened = kernel::shell::app_handle().ok_or_else(|| "Fuyu is still starting.".to_owned()).and_then(|app| entry::open(app, Reveal::Show, PLUGIN_PAGE_EVENT, serde_json::json!({ "pluginId": plugin_id })));
            if let Err(error) = opened {
                eprintln!("could not open the plugin behind a notification: {error}");
            }
        }
        Click::Press { sender, action } => super::emit_to_host(ACTION_EVENT, serde_json::json!({ "pluginId": sender, "action": action })),
    }
    true
}

pub(crate) fn replace_twin(reminder: &Reminder) -> bool {
    let Some(plugin_id) = reminder.id.strip_prefix("plugin:").and_then(|rest| rest.split(':').next()) else { return false };
    let Some(twin) = sent().take_twin(plugin_id, &reminder.title, reminder.detail.as_deref().unwrap_or_default(), unix_millis()) else { return false };
    notifications::close_reminder(&twin);
    true
}

use super::sound_service::{self, HostSoundPlayed};

pub(crate) fn play_complete() {
    if outlet::paused() {
        return;
    }
    if let Err(error) = crate::platform::sound::play(COMPLETE) {
        eprintln!("could not play the sound: {error}");
    }
}

#[host_service("sounds.play")]
fn host_play_sound(name: String, pack: Option<String>, volume: Option<f32>) -> Result<HostSoundPlayed, ServeError> {
    sound_service::play_from_host(name, pack, volume)
}

#[cfg(test)]
mod tests {
    use super::{reminder_of, HostReminder, COMPLETE};

    fn reminder(id: &str, icon: &str, snoozable: Option<bool>) -> HostReminder {
        HostReminder { id: id.into(), source: "demo".into(), icon: icon.into(), title: "Stand up".into(), detail: None, snoozable }
    }

    #[test]
    fn reminders_of_two_plugins_do_not_replace_each_other() {
        let one = reminder_of("one", None, reminder("r", "stand", Some(true))).unwrap();
        let two = reminder_of("two", Some("Two"), reminder("r", "stand", None)).unwrap();
        assert_ne!(one.id, two.id);
        assert!(one.snoozable && !two.snoozable);
        assert_eq!((one.title.as_str(), two.title.as_str()), ("Stand up", "Two · Stand up"));
        assert!(reminder_of("one", None, reminder("r", "rocket", None)).is_err());
        assert!(reminder_of("one", None, reminder("", "stand", None)).is_err());
    }

    #[test]
    fn the_bundled_sound_is_a_wave_file() {
        assert_eq!((&COMPLETE[..4], &COMPLETE[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
    }
}
