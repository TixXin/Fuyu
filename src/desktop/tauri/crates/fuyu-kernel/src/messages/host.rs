use std::{path::PathBuf, sync::Arc};

use super::engine::LockScreenPreview;
use crate::{locale::Locale, settings::Settings};

pub trait MessagesHost: Send + Sync {
    fn settings(&self) -> Arc<Settings> {
        Arc::new(Settings::default())
    }

    fn locale(&self) -> Locale {
        Locale::default()
    }

    fn plugin_notices_muted(&self, _plugin_id: &str) -> bool {
        false
    }

    fn island_open(&self) -> bool {
        false
    }

    fn yielding(&self) -> bool {
        false
    }

    fn lock_screen_policy(&self) -> (bool, LockScreenPreview) {
        (false, LockScreenPreview::ShowContent)
    }

    fn home_dir(&self) -> Option<PathBuf> {
        None
    }

    fn open_settings_section(&self, _section: &str) -> Result<(), String> {
        Ok(())
    }

    fn open_url(&self, _url: &str) {}

    fn copy_text(&self, _text: String) {}

    fn open_wechat(&self, _chat: Option<String>, _account: Option<String>) {}

    fn open_im(&self, _source: &'static str) {}

    fn apply_auto_clear(&self, _enabled: bool) {}

    fn apply_wechat_settings(
        &self,
        _expose_ui: bool,
        _hide_taskbar_button: bool,
        _watch_contacts: Vec<String>,
        _watch_allow_mentions: bool,
    ) {
    }
}

pub struct NoMessagesHost;

impl MessagesHost for NoMessagesHost {}
