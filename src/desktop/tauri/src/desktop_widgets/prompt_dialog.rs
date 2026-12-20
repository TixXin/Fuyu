use std::{
    sync::{atomic::AtomicUsize, mpsc, Arc, Mutex, OnceLock, PoisonError},
    thread,
    time::Duration,
};

use serde_json::json;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::plugin_kernel::{
    desktop_widgets_grants::{self as grants, PendingPrompt},
    system_control_grants::unix_millis,
};

use super::host::{emit_grants_changed, grants_store, prompt_coordinator};

#[derive(Clone)]
struct PromptDialogTarget {
    expected_title: String,
    parent_ns_window: usize,
    sheet_ns_window: Arc<AtomicUsize>,
}

struct WatchdogEntry {
    request_id: u64,
    cancel: mpsc::Sender<()>,
    target: PromptDialogTarget,
}

static ACTIVE_WATCHDOG_CANCEL: OnceLock<Mutex<Option<WatchdogEntry>>> = OnceLock::new();

fn watchdog_slot() -> &'static Mutex<Option<WatchdogEntry>> {
    ACTIVE_WATCHDOG_CANCEL.get_or_init(|| Mutex::new(None))
}

fn take_prompt_watchdog(request_id: u64) -> Option<PromptDialogTarget> {
    let mut guard = watchdog_slot().lock().unwrap_or_else(PoisonError::into_inner);
    if guard.as_ref().is_some_and(|entry| entry.request_id == request_id) {
        if let Some(entry) = guard.take() {
            let _ = entry.cancel.send(());
            return Some(entry.target);
        }
    }
    None
}

pub(super) fn prompt_parent_window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(main) = app.get_webview_window(crate::island::WINDOW_LABEL) {
        if main.is_visible().unwrap_or(false) && main.is_focused().unwrap_or(false) {
            return Some(main);
        }
    }
    if let Some(settings) = app.get_webview_window(crate::settings_window::WINDOW_LABEL) {
        if settings.is_visible().unwrap_or(false) && settings.is_focused().unwrap_or(false) {
            return Some(settings);
        }
    }
    None
}

fn close_stale_prompt_dialog(app: &AppHandle, target: &PromptDialogTarget) {
    #[cfg(windows)]
    {
        let _ = (app, target.parent_ns_window, &target.sheet_ns_window);
        let self_pid = std::process::id();
        let _ = fuyu_platform::win32::window::for_each_top_level_window(|hwnd| {
            let mut pid = 0u32;
            let _ = unsafe {
                windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, Some(&mut pid))
            };
            if pid != self_pid {
                return;
            }
            if fuyu_platform::win32::window::class_name(hwnd) != "#32770" {
                return;
            }
            if fuyu_platform::win32::window::window_text(hwnd, 128) == target.expected_title {
                let _ = fuyu_platform::win32::message_window::post_message(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                );
            }
        });
    }

    #[cfg(target_os = "macos")]
    {
        let title = target.expected_title.clone();
        let parent_addr = target.parent_ns_window;
        let sheet_addr = target.sheet_ns_window.load(std::sync::atomic::Ordering::Acquire);
        let _ = app.run_on_main_thread(move || {
            objc2::rc::autoreleasepool(|_| {
                let Some(mtm) = objc2::MainThreadMarker::new() else {
                    return;
                };
                let ns_app = objc2_app_kit::NSApplication::sharedApplication(mtm);
                if parent_addr != 0 {
                    for win in ns_app.windows() {
                        if objc2::rc::Retained::as_ptr(&win) as usize != parent_addr {
                            continue;
                        }
                        if let Some(sheet) = win.attachedSheet() {
                            let current_sheet_addr = objc2::rc::Retained::as_ptr(&sheet) as usize;
                            let sheet_title = sheet.title().to_string();
                            let matches_handle = sheet_addr != 0 && current_sheet_addr == sheet_addr;
                            let matches_title = !sheet_title.is_empty() && sheet_title == title;
                            if matches_handle || matches_title {
                                win.endSheet(&sheet);
                                sheet.close();
                            }
                        }
                    }
                }
                if let Some(modal) = ns_app.modalWindow() {
                    let modal_addr = objc2::rc::Retained::as_ptr(&modal) as usize;
                    let modal_title = modal.title().to_string();
                    let matches_handle = sheet_addr != 0 && modal_addr == sheet_addr;
                    let matches_title = !modal_title.is_empty() && modal_title == title;
                    if matches_handle || matches_title {
                        ns_app.abortModal();
                        modal.close();
                    }
                }
            });
        });
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (app, target);
    }
}

#[cfg(target_os = "macos")]
fn capture_attached_sheet_handle(app: &AppHandle, parent_addr: usize, slot: Arc<AtomicUsize>) {
    if parent_addr == 0 {
        return;
    }
    let _ = app.run_on_main_thread(move || {
        objc2::rc::autoreleasepool(|_| {
            let Some(mtm) = objc2::MainThreadMarker::new() else {
                return;
            };
            let ns_app = objc2_app_kit::NSApplication::sharedApplication(mtm);
            for win in ns_app.windows() {
                if objc2::rc::Retained::as_ptr(&win) as usize != parent_addr {
                    continue;
                }
                if let Some(sheet) = win.attachedSheet() {
                    slot.store(
                        objc2::rc::Retained::as_ptr(&sheet) as usize,
                        std::sync::atomic::Ordering::Release,
                    );
                }
            }
        });
    });
}

pub(super) fn expire_stale_active_if_any(app: Option<&AppHandle>, now_ms: i64) {
    let expired = prompt_coordinator()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .expire_stale_active(now_ms);
    let Some((expired_prompt, next_prompt)) = expired else {
        return;
    };
    let target = take_prompt_watchdog(expired_prompt.request_id);
    if let Some(app) = app {
        let fallback_target = target.unwrap_or_else(|| {
            let locale = fuyu_kernel::plugin_kernel::main_host::current_locale();
            let (title, _, _, _) = grants::confirm_add_text(
                &locale,
                &expired_prompt.plugin_id,
                expired_prompt.plugin_name.as_deref(),
            );
            PromptDialogTarget {
                expected_title: title,
                parent_ns_window: 0,
                sheet_ns_window: Arc::new(AtomicUsize::new(0)),
            }
        });
        close_stale_prompt_dialog(app, &fallback_target);
    }
    crate::plugin_kernel::emit_to_host(
        grants::GRANT_DECISION_HOST_EVENT,
        json!({
            "pluginId": expired_prompt.plugin_id,
            "requestId": expired_prompt.request_id,
            "granted": false,
            "reason": "timeout",
        }),
    );
    if let (Some(app), Some(next)) = (app, next_prompt) {
        dispatch_grant_prompt(app, next);
    }
}

fn spawn_prompt_watchdog(app: &AppHandle, request_id: u64, target: PromptDialogTarget) {
    let (tx, rx) = mpsc::channel::<()>();
    {
        let mut guard = watchdog_slot().lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(prev) = guard.replace(WatchdogEntry {
            request_id,
            cancel: tx,
            target: target.clone(),
        }) {
            let _ = prev.cancel.send(());
        }
    }
    let app_for_timeout = app.clone();
    let timeout = Duration::from_millis(grants::ACTIVE_PROMPT_TIMEOUT_MS.max(1) as u64);
    let _ = thread::Builder::new()
        .name("fuyu-dw-grant-watchdog".to_owned())
        .spawn(move || {
            if rx.recv_timeout(timeout).is_ok() {
                return;
            }
            let now = unix_millis();
            let expired = prompt_coordinator()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .expire_active_if_matches(request_id, now.max(grants::ACTIVE_PROMPT_TIMEOUT_MS));
            let Some((expired_prompt, next_prompt)) = expired else {
                return;
            };
            let _ = take_prompt_watchdog(request_id);
            close_stale_prompt_dialog(&app_for_timeout, &target);
            crate::plugin_kernel::emit_to_host(
                grants::GRANT_DECISION_HOST_EVENT,
                json!({
                    "pluginId": expired_prompt.plugin_id,
                    "requestId": expired_prompt.request_id,
                    "granted": false,
                    "reason": "timeout",
                }),
            );
            if let Some(next) = next_prompt {
                dispatch_grant_prompt(&app_for_timeout, next);
            }
        });
}

pub(super) fn dispatch_grant_prompt(app: &AppHandle, prompt: PendingPrompt) {
    let Some(parent) = prompt_parent_window(app) else {
        let next = prompt_coordinator()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .cancel(&prompt.plugin_id, prompt.request_id, unix_millis());
        crate::plugin_kernel::emit_to_host(
            grants::GRANT_DECISION_HOST_EVENT,
            json!({
                "pluginId": prompt.plugin_id,
                "requestId": prompt.request_id,
                "granted": false,
                "reason": "not-foreground",
            }),
        );
        if let Some(next_prompt) = next {
            dispatch_grant_prompt(app, next_prompt);
        }
        return;
    };
    let locale = fuyu_kernel::plugin_kernel::main_host::current_locale();
    let (title, body, allow, deny) =
        grants::confirm_add_text(&locale, &prompt.plugin_id, prompt.plugin_name.as_deref());
    let app_for_cb = app.clone();
    let plugin_id = prompt.plugin_id.clone();
    let request_id = prompt.request_id;
    #[cfg(target_os = "macos")]
    let parent_ns_window = parent.ns_window().ok().map(|p| p as usize).unwrap_or(0);
    #[cfg(not(target_os = "macos"))]
    let parent_ns_window = 0usize;
    let sheet_ns_window = Arc::new(AtomicUsize::new(0));
    let target = PromptDialogTarget {
        expected_title: title.clone(),
        parent_ns_window,
        sheet_ns_window: sheet_ns_window.clone(),
    };
    prompt_coordinator()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .mark_active_shown(request_id, unix_millis());
    spawn_prompt_watchdog(app, request_id, target);
    app.dialog()
        .message(body)
        .title(title)
        .kind(MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom(allow, deny))
        .parent(&parent)
        .show(move |accepted| {
            finish_grant_prompt(&app_for_cb, &plugin_id, request_id, accepted);
        });
    #[cfg(target_os = "macos")]
    capture_attached_sheet_handle(app, parent_ns_window, sheet_ns_window);
}

fn finish_grant_prompt(app: &AppHandle, plugin_id: &str, request_id: u64, accepted: bool) {
    let _ = take_prompt_watchdog(request_id);
    let now = unix_millis();
    let (effective_granted, next_prompt, updated_grants) = {
        let mut coord = prompt_coordinator().lock().unwrap_or_else(PoisonError::into_inner);
        let mut store = grants_store().lock().unwrap_or_else(PoisonError::into_inner);
        match coord.finish(&mut store, plugin_id, request_id, accepted, now) {
            Ok((effective, next)) => (effective, next, effective.then(|| store.list())),
            Err(error) => {
                eprintln!("[desktop-widgets] could not persist grant decision for {plugin_id}: {error}");
                (false, None, None)
            }
        }
    };
    if let Some(list) = updated_grants {
        emit_grants_changed(app, &list);
    }
    crate::plugin_kernel::emit_to_host(
        grants::GRANT_DECISION_HOST_EVENT,
        json!({
            "pluginId": plugin_id,
            "requestId": request_id,
            "granted": effective_granted,
        }),
    );
    if let Some(next) = next_prompt {
        dispatch_grant_prompt(app, next);
    }
}
