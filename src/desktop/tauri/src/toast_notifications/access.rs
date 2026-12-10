use std::{sync::mpsc, time::Duration};

use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};

use crate::user_error::UserError;

pub(crate) async fn request_access(app: AppHandle) -> Result<&'static str, UserError> {
    let (sender, receiver) = mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let operation = (|| {
            let listener = UserNotificationListener::Current()?;
            let access = listener.GetAccessStatus()?;
            let operation = if access == UserNotificationListenerAccessStatus::Unspecified {
                Some(listener.RequestAccessAsync()?)
            } else {
                None
            };
            windows::core::Result::Ok((access, operation))
        })();
        let _ = sender.send(operation);
    })
    .map_err(|error| UserError::new("toast.requestAccessStart", "Could not start the notification permission request.").detail(error))?;
    let (access, operation) =
        tauri::async_runtime::spawn_blocking(move || receiver.recv_timeout(Duration::from_secs(5)))
            .await
            .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
            .map_err(|error| UserError::new("toast.requestAccessStart", "Could not start the notification permission request.").detail(error))?
            .map_err(|error| UserError::new("toast.requestAccess", "Could not request Windows notification permission.").detail(error))?;
    let access = match operation {
        Some(operation) => operation
            .await
            .map_err(|error| UserError::new("toast.accessFailed", "Windows notification authorization failed.").detail(error))?,
        None => access,
    };
    Ok(match access {
        UserNotificationListenerAccessStatus::Allowed => "allowed",
        UserNotificationListenerAccessStatus::Denied => "denied",
        _ => "unspecified",
    })
}

pub(crate) fn open_settings(app: &AppHandle, access: bool) -> Result<(), UserError> {
    let url = if access {
        "ms-settings:privacy-notifications"
    } else {
        "ms-settings:notifications"
    };
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|error| UserError::new("toast.openSettings", "Could not open Windows notification settings.").detail(error))
}
