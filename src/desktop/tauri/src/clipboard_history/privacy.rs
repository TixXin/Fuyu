use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager};

use super::workers::Ticker;
#[cfg(test)]
use fuyu_kernel::clipboard_history::settings::PrivacySettings;
use super::{current_unix_millis, popup, preview_window, ClipboardHistoryItem, ClipboardHistoryService, ClipboardSource};

pub(super) const FORGET_WINDOW_MS: i64 = 2 * 60 * 1000;
const CLEARED_CONFIRM_DELAY: Duration = Duration::from_millis(500);
const SWEEP_INTERVAL: Duration = Duration::from_secs(60);
const MINUTE_MS: i64 = 60 * 1000;
pub(super) const OTHER_DEVICE_PATH: &str = "fuyu:other-device";

pub(super) const LAN_DEVICE_PATH: &str = "fuyu:lan-device";

pub(super) fn lan_device_source(name: &str) -> ClipboardSource {
    ClipboardSource {
        path: LAN_DEVICE_PATH.to_string(),
        name: name.to_string(),
    }
}

pub(super) fn other_device_source() -> ClipboardSource {
    ClipboardSource {
        path: OTHER_DEVICE_PATH.to_string(),
        name: "Other device".to_string(),
    }
}

pub(super) fn should_forget(item: &ClipboardHistoryItem, last_capture_hash: Option<&str>, now: i64) -> bool {
    let age = now.saturating_sub(item.created_at);
    !item.favorite
        && last_capture_hash == Some(item.hash.as_str())
        && (0..=FORGET_WINDOW_MS).contains(&age)
}

pub(super) fn secret_expired(item: &ClipboardHistoryItem, expiry_minutes: u32, now: i64) -> bool {
    expiry_minutes > 0
        && item.masked
        && !item.favorite
        && now.saturating_sub(item.copied_at) >= i64::from(expiry_minutes) * MINUTE_MS
}

pub(super) fn cap_text(mut text: String, html: Option<String>, limit: usize) -> (String, Option<String>, bool) {
    if limit == 0 {
        return (text, html, false);
    }
    let html = html.filter(|html| html.len() <= limit);
    if text.len() <= limit {
        return (text, html, false);
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    (text, None, true)
}

static SWEEPER: Mutex<Option<Ticker>> = Mutex::new(None);

fn sweep() {
    if let Ok(service) = super::service() {
        service.expire_secrets(current_unix_millis());
    }
}

pub(super) fn start_secret_sweeper() -> Result<(), String> {
    let mut slot = SWEEPER.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.as_ref().is_some_and(Ticker::alive) {
        return Ok(());
    }
    sweep();
    *slot = Some(Ticker::spawn("clipboard-secret-sweeper", SWEEP_INTERVAL, sweep)?);
    Ok(())
}

pub(super) fn stop_secret_sweeper() {
    let sweeper = SWEEPER.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(sweeper) = sweeper {
        sweeper.stop();
    }
}

pub(super) fn sweeper_running() -> bool {
    SWEEPER.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(Ticker::alive)
}

impl ClipboardHistoryService {
    pub(super) fn forget_if_cleared(&self) {
        thread::sleep(CLEARED_CONFIRM_DELAY);
        if !super::system::is_empty() {
            return;
        }
        let now = current_unix_millis();
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let forget = state
            .items
            .first()
            .is_some_and(|item| should_forget(item, state.last_capture_hash.as_deref(), now));
        if !forget {
            return;
        }
        let item = state.items.remove(0);
        state.last_capture_hash = None;
        self.remove_item_files(&item);
        if let Err(error) = self.persist_locked(&state) {
            eprintln!("failed to forget the cleared clipboard entry: {error}");
        }
        drop(state);
        self.emit_changed();
    }

    pub(super) fn expire_secrets(&self, now: i64) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let minutes = state.settings.privacy.secret_expiry_minutes;
        if minutes == 0 || !state.items.iter().any(|item| secret_expired(item, minutes, now)) {
            return;
        }
        let (expired, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut state.items)
            .into_iter()
            .partition(|item| secret_expired(item, minutes, now));
        state.items = kept;
        for item in &expired {
            self.remove_item_files(item);
        }
        if let Err(error) = self.persist_locked(&state) {
            eprintln!("failed to remove expired secret clipboard entries: {error}");
        }
        drop(state);
        self.emit_changed();
    }
}

pub(crate) fn effective_capture_protection(hide_from_capture: bool, recording_hides: bool, recording_shows: bool) -> bool {
    recording_hides || (!recording_shows && hide_from_capture)
}

pub(crate) fn wanted_capture_protection(hide_from_capture: bool) -> bool {
    effective_capture_protection(hide_from_capture, crate::recording::hides_own_windows(), crate::recording::records_own_windows())
}

#[cfg(windows)]
pub(crate) fn is_clipboard_window(label: &str) -> bool {
    label == popup::WINDOW_LABEL || label == preview_window::WINDOW_LABEL
}

pub(crate) fn restore_capture_protection(app: &AppHandle) {
    let hidden = super::service().and_then(|service| service.snapshot()).map(|snapshot| snapshot.settings.hide_from_capture).unwrap_or(false);
    let protected = wanted_capture_protection(hidden);
    for label in [popup::WINDOW_LABEL, preview_window::WINDOW_LABEL] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.set_content_protected(protected);
        }
    }
}

#[cfg(windows)]
pub(crate) fn unprotect_for_recording(app: &AppHandle) {
    for label in [popup::WINDOW_LABEL, preview_window::WINDOW_LABEL] {
        if let Some(hwnd) = app.get_webview_window(label).and_then(|window| window.hwnd().ok()) {
            crate::win32::window::exclude_from_capture(hwnd, false);
        }
    }
}

pub(crate) fn refocus_popup(app: &AppHandle) {
    restore_capture_protection(app);
    if let Err(error) = popup::refocus(app) {
        eprintln!("failed to give the clipboard window its focus back: {error}");
    }
}

pub(crate) fn show_popup_in_screenshot(app: &AppHandle) -> bool {
    let mut shown = false;
    for label in [popup::WINDOW_LABEL, preview_window::WINDOW_LABEL] {
        if let Some(window) = app.get_webview_window(label).filter(|window| window.is_visible().unwrap_or(false)) {
            shown |= window.set_content_protected(false).is_ok();
        }
    }
    shown
}

#[cfg(test)]
#[path = "privacy_tests.rs"]
mod tests;
