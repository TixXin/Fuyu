use std::sync::{Mutex, PoisonError};

use windows::{
    core::{IInspectable, Interface, Ref, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{NotificationSetting, ToastActivatedEventArgs, ToastNotification, ToastNotificationManager},
};

use super::notifications::{action_of_arguments, activated, toast_xml, Toast, GROUP};
use crate::win32::com::WinRtApartment;

const KEPT: usize = 16;

static SHOWN: Mutex<Vec<(String, ToastNotification)>> = Mutex::new(Vec::new());

fn allowed(setting: windows::core::Result<NotificationSetting>) -> bool {
    !matches!(setting, Ok(setting) if setting != NotificationSetting::Enabled)
}

pub(super) fn os_ready(app_id: &str) -> bool {
    let check = || -> windows::core::Result<bool> {
        let _apartment = WinRtApartment::multithreaded()?;
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?;
        Ok(allowed(notifier.Setting()))
    };
    check().unwrap_or(false)
}

pub(super) fn show(app_id: &str, toast: &Toast) -> windows::core::Result<bool> {
    let _apartment = WinRtApartment::multithreaded()?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?;
    if !allowed(notifier.Setting()) {
        return Ok(false);
    }
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(toast_xml(toast)))?;
    let notification = ToastNotification::CreateToastNotification(&xml)?;
    notification.SetTag(&HSTRING::from(&toast.tag))?;
    notification.SetGroup(&HSTRING::from(GROUP))?;
    let tag = toast.tag.clone();
    notification.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_sender: Ref<ToastNotification>, args: Ref<IInspectable>| {
            let arguments = args
                .as_ref()
                .and_then(|args| args.cast::<ToastActivatedEventArgs>().ok())
                .and_then(|args| args.Arguments().ok())
                .map(|arguments| arguments.to_string())
                .unwrap_or_default();
            activated(&tag, action_of_arguments(&arguments));
            Ok(())
        },
    ))?;
    notifier.Show(&notification)?;
    let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    shown.retain(|(kept, _)| kept != &toast.tag);
    if shown.len() >= KEPT {
        shown.remove(0);
    }
    shown.push((toast.tag.clone(), notification));
    Ok(true)
}

pub(super) fn close(app_id: &str, tag: &str) -> windows::core::Result<bool> {
    let _apartment = WinRtApartment::multithreaded()?;
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner).retain(|(kept, _)| kept != tag);
    ToastNotificationManager::History()?.RemoveGroupedTagWithId(&HSTRING::from(tag), &HSTRING::from(GROUP), &HSTRING::from(app_id))?;
    Ok(true)
}
