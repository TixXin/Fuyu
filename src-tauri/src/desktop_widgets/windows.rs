use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

use super::{
    geometry::{pick_monitor_index, point_in_widget_rects, suspend_due, WidgetRect},
    DesktopMonitorInfo, DesktopWidgetsStatus, WINDOW_LABEL,
};
use crate::{island, island::screen, user_error::UserError, win32};

const WINDOW_URL: &str = "index.html?window=desktop-widgets";
const VISIBILITY_EVENT: &str = "desktop-widgets-visibility";
const OPEN_PAGE_EVENT: &str = "tray-menu-open-page";
const ACTIVE_POLL_MS: u64 = 24;
const IDLE_POLL_MS: u64 = 52;
const OCCLUSION_CHECK_MS: u64 = 2_000;
const SUSPEND_AFTER_MS: u64 = 30_000;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopWidgetsVisibilityPayload {
    visible: bool,
    occluded: bool,
    suspended: bool,
}

#[derive(Default)]
struct RuntimeState {
    enabled: bool,
    monitor_key: Option<String>,
    work_rect: Option<(i32, i32, i32, i32)>,
    rects: Vec<WidgetRect>,
    interactive: bool,
    occluded: bool,
    suspended: bool,
    occluded_since_ms: Option<u64>,
}

struct WatchSnapshot {
    enabled: bool,
    monitor_key: Option<String>,
    work_rect: Option<(i32, i32, i32, i32)>,
    rects: Vec<WidgetRect>,
    interactive: bool,
    occluded: bool,
    suspended: bool,
    occluded_since_ms: Option<u64>,
}

static STATE: OnceLock<Mutex<RuntimeState>> = OnceLock::new();
static WORKER_RUNNING: AtomicBool = AtomicBool::new(false);
static WORKER_STOP: AtomicBool = AtomicBool::new(false);

fn state_lock() -> &'static Mutex<RuntimeState> {
    STATE.get_or_init(|| Mutex::new(RuntimeState::default()))
}

fn monitor_key_of(monitor: &Monitor) -> String {
    let origin = screen::monitor_origin(monitor);
    let size = screen::monitor_size(monitor);
    format!("{},{}:{}x{}", origin.x, origin.y, size.width, size.height)
}

fn monitor_label(monitor: &Monitor, index: usize) -> String {
    monitor
        .name()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| format!("Display {}", index + 1))
}

pub(crate) fn list_monitors(app: &AppHandle) -> Vec<DesktopMonitorInfo> {
    let monitors = app.available_monitors().unwrap_or_default();
    let primary_key = app.primary_monitor().ok().flatten().map(|monitor| monitor_key_of(&monitor));
    monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| {
            let key = monitor_key_of(monitor);
            let size = screen::monitor_size(monitor);
            DesktopMonitorInfo {
                is_primary: primary_key.as_deref() == Some(key.as_str()),
                name: monitor_label(monitor, index),
                key,
                width: size.width,
                height: size.height,
                scale_factor: screen::monitor_scale(monitor),
            }
        })
        .collect()
}

fn resolve_monitor(app: &AppHandle, preferred: Option<&str>) -> Option<(Monitor, String)> {
    let monitors = app.available_monitors().ok()?;
    let keys: Vec<String> = monitors.iter().map(monitor_key_of).collect();
    let primary_key = app.primary_monitor().ok().flatten().map(|monitor| monitor_key_of(&monitor));
    let primary_index = primary_key.and_then(|target| keys.iter().position(|key| key == &target));
    let index = pick_monitor_index(preferred, &keys, primary_index)?;
    let key = keys.get(index)?.clone();
    monitors.into_iter().nth(index).map(|monitor| (monitor, key))
}

fn position_window_to_monitor(window: &WebviewWindow, monitor: &Monitor) -> Result<(i32, i32, i32, i32), String> {
    let (x, y, width, height) = screen::monitor_work_rect(monitor);
    let w = width.max(1) as u32;
    let h = height.max(1) as u32;
    screen::set_window_position(window, PhysicalPosition::new(x, y))?;
    screen::set_window_size(window, PhysicalSize::new(w, h))?;
    if let Ok(hwnd) = window.hwnd() {
        let _ = win32::desktop_layer::send_to_bottom(hwnd);
    }
    Ok((x, y, width, height))
}

fn ensure_window(app: &AppHandle, monitor: &Monitor) -> Result<(WebviewWindow, (i32, i32, i32, i32)), String> {
    if let Some(existing) = app.get_webview_window(WINDOW_LABEL) {
        let work = position_window_to_monitor(&existing, monitor)?;
        if let Ok(hwnd) = existing.hwnd() {
            let _ = win32::desktop_layer::attach_to_desktop(hwnd);
            if !win32::window::is_visible(hwnd) {
                win32::window::show_without_activating(hwnd);
            }
            let _ = win32::desktop_layer::send_to_bottom(hwnd);
        }
        return Ok((existing, work));
    }
    let (_, _, width, height) = screen::monitor_work_rect(monitor);
    let scale = screen::monitor_scale(monitor).max(1.0);
    let window = WebviewWindowBuilder::new(app, WINDOW_LABEL, WebviewUrl::App(WINDOW_URL.into()))
        .title("Fuyu Desktop Widgets")
        .inner_size((f64::from(width.max(320)) / scale).max(320.0), (f64::from(height.max(240)) / scale).max(240.0))
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(false)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|error| format!("Could not create desktop widgets window: {error}"))?;
    let work = position_window_to_monitor(&window, monitor)?;
    if let Ok(hwnd) = window.hwnd() {
        let _ = win32::desktop_layer::attach_to_desktop(hwnd);
        let _ = win32::desktop_layer::set_click_through(hwnd, true);
        win32::window::show_without_activating(hwnd);
        let _ = win32::desktop_layer::send_to_bottom(hwnd);
    }
    let handle = app.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if let Some(win) = handle.get_webview_window(WINDOW_LABEL) {
                let _ = win.hide();
            }
        }
    });
    Ok((window, work))
}

fn destroy_window(app: &AppHandle) {
    WORKER_STOP.store(true, Ordering::SeqCst);
    if let Ok(mut guard) = state_lock().lock() {
        guard.enabled = false;
        guard.work_rect = None;
        guard.interactive = false;
        guard.occluded = false;
        guard.suspended = false;
        guard.occluded_since_ms = None;
    }
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        if let Ok(hwnd) = window.hwnd() {
            win32::desktop_layer::detach_from_desktop(hwnd);
        }
        let _ = window.hide();
        let _ = window.destroy();
    }
}

fn emit_visibility(app: &AppHandle, occluded: bool, suspended: bool) {
    let _ = app.emit_to(
        WINDOW_LABEL,
        VISIBILITY_EVENT,
        DesktopWidgetsVisibilityPayload {
            visible: !occluded && !suspended,
            occluded,
            suspended,
        },
    );
}

fn start_worker(app: &AppHandle) {
    WORKER_STOP.store(false, Ordering::SeqCst);
    if WORKER_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    let _ = thread::Builder::new().name("desktop-widgets-watch".into()).spawn(move || {
        let started = Instant::now();
        let mut last_occlusion_ms: u64 = 0;
        let mut click_through = true;
        let own_pid = std::process::id();
        loop {
            if WORKER_STOP.load(Ordering::SeqCst) {
                break;
            }
            let Some(window) = handle.get_webview_window(WINDOW_LABEL) else {
                break;
            };
            let Ok(hwnd) = window.hwnd() else {
                thread::sleep(Duration::from_millis(IDLE_POLL_MS));
                continue;
            };
            let snapshot = match state_lock().lock() {
                Ok(guard) => WatchSnapshot {
                    enabled: guard.enabled,
                    monitor_key: guard.monitor_key.clone(),
                    work_rect: guard.work_rect,
                    rects: guard.rects.clone(),
                    interactive: guard.interactive,
                    occluded: guard.occluded,
                    suspended: guard.suspended,
                    occluded_since_ms: guard.occluded_since_ms,
                },
                Err(_) => break,
            };
            if !snapshot.enabled {
                break;
            }
            let now_ms = started.elapsed().as_millis() as u64;
            let hit = snapshot.interactive
                || win32::window::window_rect(hwnd)
                    .zip(win32::window::cursor_position())
                    .zip(screen::window_scale(&window).ok())
                    .is_some_and(|((rect, cursor), scale)| {
                        point_in_widget_rects(
                            f64::from(rect.left),
                            f64::from(rect.top),
                            scale,
                            &snapshot.rects,
                            f64::from(cursor.x),
                            f64::from(cursor.y),
                        )
                    });
            let should_pass_through = !hit;
            if should_pass_through != click_through
                && win32::desktop_layer::set_click_through(hwnd, should_pass_through)
            {
                click_through = should_pass_through;
            }
            if hit && snapshot.suspended {
                let resume_handle = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    if let Some(win) = resume_handle.get_webview_window(WINDOW_LABEL) {
                        let _ = win32::desktop_layer::resume_window_webview(&win);
                    }
                });
                if let Ok(mut guard) = state_lock().lock() {
                    guard.suspended = false;
                    guard.occluded = false;
                    guard.occluded_since_ms = None;
                }
                emit_visibility(&handle, false, false);
            }
            if now_ms.saturating_sub(last_occlusion_ms) >= OCCLUSION_CHECK_MS {
                last_occlusion_ms = now_ms;
                let mut current_work = snapshot.work_rect;
                if let Some((monitor, resolved_key)) = resolve_monitor(&handle, snapshot.monitor_key.as_deref()) {
                    let next_work = screen::monitor_work_rect(&monitor);
                    if current_work != Some(next_work) {
                        current_work = Some(next_work);
                        let move_handle = handle.clone();
                        let key_copy = resolved_key.clone();
                        let _ = handle.run_on_main_thread(move || {
                            if let (Some(win), Some((mon, _))) =
                                (move_handle.get_webview_window(WINDOW_LABEL), resolve_monitor(&move_handle, Some(&key_copy)))
                            {
                                let _ = position_window_to_monitor(&win, &mon);
                            }
                        });
                        if let Ok(mut guard) = state_lock().lock() {
                            guard.work_rect = current_work;
                            guard.monitor_key = Some(resolved_key);
                        }
                    }
                }
                let occluded = current_work.is_some_and(|work| {
                    win32::desktop_layer::is_work_area_occluded(hwnd, own_pid, work)
                });
                let next_since = if occluded { snapshot.occluded_since_ms.or(Some(now_ms)) } else { None };
                let mut next_suspended = snapshot.suspended;
                if occluded && !snapshot.suspended && suspend_due(next_since, now_ms, SUSPEND_AFTER_MS) {
                    let suspend_handle = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        if let Some(win) = suspend_handle.get_webview_window(WINDOW_LABEL) {
                            let _ = win32::desktop_layer::suspend_window_webview(&win);
                        }
                    });
                    next_suspended = true;
                } else if !occluded && snapshot.suspended {
                    let resume_handle = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        if let Some(win) = resume_handle.get_webview_window(WINDOW_LABEL) {
                            let _ = win32::desktop_layer::resume_window_webview(&win);
                        }
                    });
                    next_suspended = false;
                }
                if occluded != snapshot.occluded || next_suspended != snapshot.suspended {
                    emit_visibility(&handle, occluded, next_suspended);
                }
                if let Ok(mut guard) = state_lock().lock() {
                    guard.occluded = occluded;
                    guard.suspended = next_suspended;
                    guard.occluded_since_ms = next_since;
                }
            }
            thread::sleep(Duration::from_millis(if hit || snapshot.interactive { ACTIVE_POLL_MS } else { IDLE_POLL_MS }));
        }
        WORKER_RUNNING.store(false, Ordering::SeqCst);
    });
}

pub(crate) fn status(app: &AppHandle) -> DesktopWidgetsStatus {
    let open = app.get_webview_window(WINDOW_LABEL).is_some();
    let (visible, suspended, monitor_key) = state_lock()
        .lock()
        .map(|guard| (open && !guard.occluded && !guard.suspended, guard.suspended, guard.monitor_key.clone()))
        .unwrap_or((open, false, None));
    DesktopWidgetsStatus {
        supported: true,
        open,
        visible,
        suspended,
        monitor_key,
        platform: "windows".to_string(),
    }
}

pub(crate) fn set_enabled(
    app: AppHandle,
    enabled: bool,
    monitor_key: Option<String>,
) -> Result<DesktopWidgetsStatus, UserError> {
    let handle = app.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let result = if !enabled {
            destroy_window(&handle);
            Ok(())
        } else {
            let Some((monitor, resolved_key)) = resolve_monitor(&handle, monitor_key.as_deref()) else {
                let _ = tx.send(Err("No display was found for desktop widgets.".to_string()));
                return;
            };
            ensure_window(&handle, &monitor).map(|(_, work)| {
                if let Ok(mut guard) = state_lock().lock() {
                    guard.enabled = true;
                    guard.monitor_key = Some(resolved_key);
                    guard.work_rect = Some(work);
                    guard.occluded = false;
                    guard.suspended = false;
                    guard.occluded_since_ms = None;
                }
                start_worker(&handle);
            })
        };
        let _ = tx.send(result);
    })
    .map_err(|error| UserError::from(error.to_string()))?;
    rx.recv()
        .map_err(|error| UserError::from(error.to_string()))?
        .map_err(UserError::from)?;
    Ok(status(&app))
}

pub(crate) fn set_rects(rects: Vec<WidgetRect>) {
    if let Ok(mut guard) = state_lock().lock() {
        guard.rects = rects;
    }
}

pub(crate) fn set_interactive(interactive: bool) {
    if let Ok(mut guard) = state_lock().lock() {
        guard.interactive = interactive;
    }
}

pub(crate) fn open_island_page(app: &AppHandle, page: String) {
    let _ = island::show_island(app);
    let _ = app.emit_to(island::WINDOW_LABEL, OPEN_PAGE_EVENT, page);
}

pub(crate) fn shutdown() {
    WORKER_STOP.store(true, Ordering::SeqCst);
}
