use fuyu_kernel::notification_diagnostics::{VerificationMetadata, VerificationProbes};
use tauri::{AppHandle, Manager};

use crate::{qq_notifications, user_error::UserError, wechat_reminders};

pub use fuyu_kernel::notification_diagnostics::verification_identifier;

pub fn start(app: &AppHandle) -> Result<(), UserError> {
    let meta = VerificationMetadata {
        app_version: app.package_info().version.to_string(),
        app_identifier: app.config().identifier.clone(),
        native_app_data_directory: app.path().app_data_dir().ok(),
    };
    let app_handle = app.clone();
    let probes = VerificationProbes {
        read_qq: Box::new(qq_notifications::diagnostic_state),
        read_wechat: Box::new(wechat_reminders::diagnostic_state),
        window_visible: Box::new(move || {
            app_handle
                .get_webview_window(crate::island::WINDOW_LABEL)
                .is_some_and(|window| window.is_visible().unwrap_or(false))
        }),
    };
    fuyu_kernel::notification_diagnostics::start_with(meta, probes)
}
