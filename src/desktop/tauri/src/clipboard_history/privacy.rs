use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager};

pub(super) use fuyu_kernel::clipboard_history::privacy::{cap_text, lan_device_source, other_device_source, secret_expired, should_forget};
use super::workers::Ticker;
use super::{current_unix_millis, popup, preview_window, ClipboardHistoryService};

const CLEARED_CONFIRM_DELAY: Duration = Duration::from_millis(500);
const SWEEP_INTERVAL: Duration = Duration::from_secs(60);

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
mod tests {
    use super::effective_capture_protection;
    use fuyu_kernel::clipboard_history::settings::ClipboardHistorySettings;

    #[test]
    fn capture_hiding_defaults_to_off_and_yields_to_recording_mode() {
        assert!(!ClipboardHistorySettings::default().hide_from_capture);
        assert!(!effective_capture_protection(false, false, false));
        assert!(effective_capture_protection(true, false, false));
        assert!(effective_capture_protection(false, true, false));
        assert!(!effective_capture_protection(true, false, true));
    }
}
