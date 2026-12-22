use std::{path::PathBuf, sync::Arc};

use fuyu_kernel::{
    locale::Locale,
    messages::{engine::LockScreenPreview, host::MessagesHost},
    settings::Settings,
};
use tauri::{AppHandle, Manager};

pub(super) struct MessagesShell {
    app: AppHandle,
}

impl MessagesShell {
    pub(super) fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl MessagesHost for MessagesShell {
    fn settings(&self) -> Arc<Settings> {
        crate::kernel::settings()
    }

    fn locale(&self) -> Locale {
        crate::kernel::locale()
    }

    fn plugin_notices_muted(&self, plugin_id: &str) -> bool {
        crate::kernel::plugin_notices_muted(plugin_id)
    }

    fn island_open(&self) -> bool {
        crate::kernel::shell::island_open()
    }

    fn yielding(&self) -> bool {
        crate::coexist::yielding()
    }

    fn lock_screen_policy(&self) -> (bool, LockScreenPreview) {
        lock_screen_policy(&self.app)
    }

    fn home_dir(&self) -> Option<PathBuf> {
        crate::home_dir::fuyu_home(self.app.path()).ok()
    }

    fn open_settings_section(&self, section: &str) -> Result<(), String> {
        crate::settings_window::open_section(&self.app, section)
    }

    fn open_url(&self, url: &str) {
        let url = url.to_owned();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(error) = tauri_plugin_opener::open_url(&url, None::<&str>) {
                eprintln!("failed to open mail web url: {error}");
            }
        });
    }

    fn copy_text(&self, text: String) {
        tauri::async_runtime::spawn(async move {
            let _ = crate::clipboard_history::concealed::copy_concealed_text(text).await;
        });
    }

    fn open_wechat(&self, chat: Option<String>, account: Option<String>) {
        crate::wechat_reminders::open_from_reminder(chat, account);
    }

    fn open_im(&self, source: &'static str) {
        crate::im_sources::open_from_reminder(source);
    }

    fn apply_auto_clear(&self, enabled: bool) {
        crate::qq_notifications::apply_auto_clear(enabled);
        crate::wechat_reminders::apply_auto_clear(enabled);
        crate::im_sources::apply_auto_clear_all(enabled);
    }

    fn apply_wechat_settings(
        &self,
        expose_ui: bool,
        hide_taskbar_button: bool,
        watch_contacts: Vec<String>,
        watch_allow_mentions: bool,
    ) {
        crate::wechat_reminders::apply_settings(expose_ui, hide_taskbar_button, watch_contacts, watch_allow_mentions);
    }
}

pub(super) fn lock_screen_policy(app: &AppHandle) -> (bool, LockScreenPreview) {
    if !crate::platform::session::is_locked() {
        return (false, LockScreenPreview::ShowContent);
    }
    let preview = if crate::platform::session::lock_screen_shows_notification_content(&app.config().identifier) {
        LockScreenPreview::ShowContent
    } else {
        LockScreenPreview::HideContent
    };
    (true, preview)
}
