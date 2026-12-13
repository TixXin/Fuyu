use tauri::AppHandle;
#[cfg(windows)]
use std::sync::Mutex;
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
#[cfg(windows)]
use fuyu_kernel::system::agent_notifications::{keep_shown, opened_event_for_group};
#[cfg(target_os = "macos")]
use fuyu_kernel::system::agent_notifications::opened_event_for_tag;
use fuyu_kernel::system::agent_notifications::{valid, valid_agent, MAX_TAG, TODO_GROUP, TODO_TAG_PREFIX};

#[cfg(windows)]
static SHOWN: Mutex<Vec<(&'static str, ToastNotification)>> = Mutex::new(Vec::new());

#[cfg(any(windows, target_os = "macos"))]
fn emit_opened(app: &AppHandle, event: &'static str, tag: String) {
    let _ = crate::island::entry::open(app, crate::island::entry::Reveal::AsIs, event, tag);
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
