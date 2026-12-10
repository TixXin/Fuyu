use tauri::AppHandle;
#[cfg(windows)]
use std::sync::Mutex;
#[cfg(any(windows, target_os = "macos"))]
use tauri::Emitter;
#[cfg(windows)]
use windows::{
    core::{HSTRING, IInspectable},
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager},
};

#[cfg(windows)]
use super::update_notifications::escape_xml;
#[cfg(windows)]
use crate::win32::com::WinRtApartment;

#[cfg(any(windows, target_os = "macos", test))]
const OPENED_EVENT: &str = "agent-notification-opened";
#[cfg(any(windows, target_os = "macos", test))]
const TODO_OPENED_EVENT: &str = "todo-notification-opened";
const MAX_TAG: usize = 64;
#[cfg(any(windows, test))]
const KEPT: usize = 8;
const TODO_GROUP: &str = "todos";
const TODO_TAG_PREFIX: &str = "todo:";
#[cfg(windows)]
static SHOWN: Mutex<Vec<(&'static str, ToastNotification)>> = Mutex::new(Vec::new());

#[cfg(any(target_os = "macos", test))]
fn opened_event_for_tag(tag: &str) -> &'static str {
    if tag.starts_with(TODO_TAG_PREFIX) {
        TODO_OPENED_EVENT
    } else {
        OPENED_EVENT
    }
}

#[cfg(any(windows, test))]
fn opened_event_for_group(group: &str) -> &'static str {
    if group == TODO_GROUP {
        TODO_OPENED_EVENT
    } else {
        OPENED_EVENT
    }
}

#[cfg(any(windows, test))]
fn keep_shown<T>(shown: &mut Vec<(&'static str, T)>, group: &'static str, item: T) {
    if shown.iter().filter(|(kept, _)| *kept == group).count() >= KEPT {
        if let Some(oldest) = shown.iter().position(|(kept, _)| *kept == group) {
            shown.remove(oldest);
        }
    }
    shown.push((group, item));
}

#[cfg(any(windows, target_os = "macos"))]
fn emit_opened(app: &AppHandle, event: &'static str, tag: String) {
    let _ = app.emit_to(crate::island::WINDOW_LABEL, event, tag);
}

pub(crate) fn init(#[cfg_attr(not(target_os = "macos"), allow(unused_variables))] app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let handle = app.clone();
        crate::macos::notifications::install_delegate(move |tag| {
            emit_opened(&handle, opened_event_for_tag(&tag), tag);
        });
    }
}

fn valid(tag: &str, title: &str, body: &str) -> bool {
    !tag.is_empty() && tag.len() <= MAX_TAG && !title.is_empty() && title.len() <= 512 && body.len() <= 4096
}

fn valid_agent(tag: &str, title: &str, body: &str) -> bool {
    valid(tag, title, body) && !tag.starts_with(TODO_TAG_PREFIX)
}

#[cfg(windows)]
fn show(app: AppHandle, group: &'static str, tag: String, title: String, body: String) -> windows::core::Result<bool> {
    let _apartment = WinRtApartment::multithreaded()?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(&app.config().identifier))?;
    if notifier.Setting()? != NotificationSetting::Enabled { return Ok(false); }
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape_xml(&title), escape_xml(&body),
    )))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    toast.SetTag(&HSTRING::from(&tag))?;
    toast.SetGroup(&HSTRING::from(group))?;
    let event = opened_event_for_group(group);
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, _| {
        emit_opened(&app, event, tag.clone());
        Ok(())
    }))?;
    notifier.Show(&toast)?;
    let mut shown = SHOWN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    keep_shown(&mut shown, group, toast);
    Ok(true)
}

#[cfg(target_os = "macos")]
fn show(app: AppHandle, _group: &'static str, tag: String, title: String, body: String) -> Result<bool, String> {
    let sent = crate::macos::notifications::notify(&tag, &title, &body, move |opened| {
        emit_opened(&app, opened_event_for_tag(&opened), opened);
    });
    Ok(sent)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show(_app: AppHandle, _group: &'static str, _tag: String, _title: String, _body: String) -> Result<bool, String> {
    Ok(false)
}

#[tauri::command]
pub async fn agent_notify(app: AppHandle, tag: String, title: String, body: String) -> bool {
    if !valid_agent(&tag, &title, &body) { return false; }
    tauri::async_runtime::spawn_blocking(move || show(app, "agent", tag, title, body).unwrap_or(false))
        .await.unwrap_or(false)
}

#[tauri::command]
pub async fn todo_notify(app: AppHandle, tag: String, title: String, body: String) -> bool {
    if !valid(&tag, &title, &body) { return false; }
    let tagged = if tag.starts_with(TODO_TAG_PREFIX) { tag } else { format!("{TODO_TAG_PREFIX}{tag}") };
    if tagged.len() > MAX_TAG { return false; }
    tauri::async_runtime::spawn_blocking(move || show(app, TODO_GROUP, tagged, title, body).unwrap_or(false))
        .await.unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::{keep_shown, opened_event_for_group, opened_event_for_tag, valid, valid_agent, KEPT, OPENED_EVENT, TODO_GROUP, TODO_OPENED_EVENT};

    #[test]
    fn rejects_empty_or_oversized_input() {
        assert!(valid("claude:1", "Claude", ""));
        assert!(!valid("", "Claude", "body"));
        assert!(!valid(&"x".repeat(65), "Claude", "body"));
        assert!(!valid("claude:1", "", "body"));
        assert!(!valid("claude:1", "Claude", &"x".repeat(4097)));
    }

    #[test]
    fn agent_notify_rejects_todo_prefixed_tags() {
        assert!(!valid_agent("todo:123", "Claude", "body"));
        assert!(valid_agent("claude:123", "Claude", "body"));
        assert!(valid("todo:123", "Todo", "body"));
    }

    #[test]
    fn routes_opened_event_by_tag_prefix() {
        assert_eq!(opened_event_for_tag("todo:12345678"), TODO_OPENED_EVENT);
        assert_eq!(opened_event_for_tag("claude:session-1"), OPENED_EVENT);
        assert_eq!(opened_event_for_group(TODO_GROUP), TODO_OPENED_EVENT);
        assert_eq!(opened_event_for_group("agent"), OPENED_EVENT);
    }

    #[test]
    fn a_burst_of_todo_toasts_keeps_every_agent_toast_clickable() {
        let mut shown = Vec::new();
        for index in 0..KEPT {
            keep_shown(&mut shown, "agent", index);
        }
        for index in 100..120 {
            keep_shown(&mut shown, TODO_GROUP, index);
        }
        let of = |shown: &[(&str, usize)], group: &str| {
            shown.iter().filter(|(kept, _)| *kept == group).map(|(_, item)| *item).collect::<Vec<_>>()
        };
        assert_eq!(of(&shown, "agent"), (0..KEPT).collect::<Vec<_>>());
        assert_eq!(of(&shown, TODO_GROUP), (120 - KEPT..120).collect::<Vec<_>>());
        keep_shown(&mut shown, "agent", 50);
        assert_eq!(of(&shown, "agent"), (1..KEPT).chain([50]).collect::<Vec<_>>());
        assert_eq!(of(&shown, TODO_GROUP).len(), KEPT);
    }
}
