use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Condvar, Mutex, OnceLock, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

use super::{
    geometry::{
        canvas_url_for_monitor, clamp_frame, frame_payload, normalize_requested_keys, plan_canvas_move,
        point_in_widget_rects, resolve_active_monitor_keys, resolve_cursor_target, window_label_for_slot,
        CanvasFrame, CanvasFramePayload, DesktopCursorTarget, MonitorSample, WidgetRect,
    },
    reattach::{should_keep_worker_running, should_restart_worker_on_exit},
    DesktopMonitorInfo, DesktopWidgetsStatus,
};
use crate::{island::screen, user_error::UserError};

#[cfg(windows)]
use super::reattach::{needs_desktop_owner_lookup, CanvasPatrolSlot};

const VISIBILITY_EVENT: &str = "desktop-widgets-visibility";
const FRAME_EVENT: &str = "desktop-widgets-frame";
const MONITORS_CHANGED_EVENT: &str = "desktop-widgets-monitors-changed";
const SETTINGS_WINDOW_LABEL: &str = "settings";
const ACTIVE_POLL_MS: u64 = 24;
const IDLE_POLL_MS: u64 = 52;
const RESTING_POLL_MS: u64 = 120;
const OCCLUSION_CHECK_MS: u64 = 2_000;
#[cfg(windows)]
const SUSPEND_AFTER_MS: u64 = 30_000;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopWidgetsVisibilityPayload {
    visible: bool,
    occluded: bool,
    suspended: bool,
}

#[derive(Clone)]
struct CanvasSlot {
    label: String,
    monitor_key: String,
    work_rect: (i32, i32, i32, i32),
    rects: Vec<WidgetRect>,
    interactive: bool,
    click_through: bool,
    occluded: bool,
    suspended: bool,
    occluded_since_ms: Option<u64>,
}

#[derive(Default)]
struct RuntimeState {
    enabled: bool,
    preferred_monitor_key: Option<String>,
    requested_monitor_keys: Vec<String>,
    next_slot_id: usize,
    slots: Vec<CanvasSlot>,
    last_monitors: Vec<DesktopMonitorInfo>,
}

static STATE: OnceLock<Mutex<RuntimeState>> = OnceLock::new();
static WORKER_RUNNING: AtomicBool = AtomicBool::new(false);
static WORKER_STOP: AtomicBool = AtomicBool::new(false);
static WORKER_WAKE: OnceLock<(Mutex<bool>, Condvar)> = OnceLock::new();

fn state_lock() -> &'static Mutex<RuntimeState> {
    STATE.get_or_init(|| Mutex::new(RuntimeState::default()))
}

fn worker_wake() -> &'static (Mutex<bool>, Condvar) {
    WORKER_WAKE.get_or_init(|| (Mutex::new(false), Condvar::new()))
}

fn notify_worker() {
    let (lock, cvar) = worker_wake();
    let mut flag = lock.lock().unwrap_or_else(PoisonError::into_inner);
    *flag = true;
    cvar.notify_all();
}

fn wait_worker(duration: Duration) {
    let (lock, cvar) = worker_wake();
    let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
    if *guard {
        *guard = false;
        return;
    }
    let (mut guard, _) = cvar
        .wait_timeout(guard, duration)
        .unwrap_or_else(PoisonError::into_inner);
    *guard = false;
}

fn platform_name() -> &'static str {
    #[cfg(windows)]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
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
            let (scale, work) = (screen::monitor_scale(monitor), screen::monitor_work_rect(monitor));
            DesktopMonitorInfo {
                is_primary: primary_key.as_deref() == Some(key.as_str()),
                name: monitor_label(monitor, index),
                key,
                width: size.width,
                height: size.height,
                scale_factor: scale,
                work_width: f64::from(work.2.max(1)) / scale.max(0.1),
                work_height: f64::from(work.3.max(1)) / scale.max(0.1),
            }
        })
        .collect()
}

use super::native::{
    attach_canvas, canvas_click_through_is, detach_canvas, keep_canvas_bottom,
    schedule_resume_canvas, set_canvas_click_through,
};

#[cfg(windows)]
fn set_win32_bounds(window: &WebviewWindow, x: i32, y: i32, w: u32, h: u32) -> bool {
    let Ok(hwnd) = window.hwnd() else { return false };
    let ok = crate::win32::window::set_bounds(hwnd, x, y, w, h);
    if ok
        && screen::window_position(window)
            .ok()
            .zip(screen::window_size(window).ok())
            .is_some_and(|(p, s)| (p.x, p.y, s.width, s.height) != (x, y, w, h))
    {
        let _ = crate::win32::window::set_bounds(hwnd, x, y, w, h);
    }
    ok
}

fn position_window_to_monitor(window: &WebviewWindow, monitor: &Monitor) -> Result<(i32, i32, i32, i32), String> {
    let (x, y, width, height) = screen::monitor_work_rect(monitor);
    let (w, h) = (width.max(1) as u32, height.max(1) as u32);
    #[cfg(windows)]
    let applied = set_win32_bounds(window, x, y, w, h);
    #[cfg(not(windows))]
    let applied = false;
    if !applied {
        screen::set_window_position(window, PhysicalPosition::new(x, y))?;
        screen::set_window_size(window, PhysicalSize::new(w, h))?;
    }
    keep_canvas_bottom(window);
    Ok((x, y, width, height))
}

fn resync_slot_after_dpi_change(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let monitor_key = state_lock()
        .lock()
        .ok()
        .and_then(|guard| guard.slots.iter().find(|slot| slot.label == label).map(|slot| slot.monitor_key.clone()));
    let Some(monitor_key) = monitor_key else {
        return;
    };
    let monitors = app.available_monitors().unwrap_or_default();
    let Some(monitor) = monitors.iter().find(|mon| monitor_key_of(mon) == monitor_key) else {
        return;
    };
    let next_work = screen::monitor_work_rect(monitor);
    let out_of_bounds = screen::window_position(&window)
        .ok()
        .zip(screen::window_size(&window).ok())
        .is_some_and(|(pos, size)| {
            pos.x < next_work.0
                || pos.y < next_work.1
                || pos.x + size.width as i32 > next_work.0 + next_work.2
                || pos.y + size.height as i32 > next_work.1 + next_work.3
        });
    let work = if out_of_bounds {
        position_window_to_monitor(&window, monitor).unwrap_or(next_work)
    } else {
        next_work
    };
    if let Ok(mut guard) = state_lock().lock() {
        if let Some(slot) = guard.slots.iter_mut().find(|slot| slot.label == label) {
            slot.work_rect = work;
        }
    }
    emit_frame(app, &window, work, out_of_bounds);
}

fn create_canvas_window(
    app: &AppHandle,
    label: &str,
    monitor: &Monitor,
    monitor_key: &str,
) -> Result<(i32, i32, i32, i32), String> {
    let (_, _, width, height) = screen::monitor_work_rect(monitor);
    let scale = screen::monitor_scale(monitor).max(1.0);
    let url = canvas_url_for_monitor(monitor_key);
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title("Fuyu Desktop Widgets")
        .inner_size(
            (f64::from(width.max(320)) / scale).max(320.0),
            (f64::from(height.max(240)) / scale).max(240.0),
        )
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(false)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|error| format!("Could not create desktop widgets window {label}: {error}"))?;
    let work = position_window_to_monitor(&window, monitor)?;
    attach_canvas(&window)?;
    let handle = app.clone();
    let close_label = label.to_string();
    window.on_window_event(move |event| {
        match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                if let Some(win) = handle.get_webview_window(&close_label) {
                    let _ = win.hide();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                let sync_handle = handle.clone();
                let sync_label = close_label.clone();
                let _ = handle.run_on_main_thread(move || {
                    resync_slot_after_dpi_change(&sync_handle, &sync_label);
                });
            }
            _ => {}
        }
    });
    Ok(work)
}

fn close_canvas_window(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        detach_canvas(&window);
        let _ = window.hide();
        let _ = window.destroy();
    }
}

fn destroy_all_windows(app: &AppHandle) {
    let labels: Vec<String> = state_lock()
        .lock()
        .map(|mut guard| {
            guard.enabled = false;
            guard.slots.drain(..).map(|slot| slot.label).collect()
        })
        .unwrap_or_default();
    for label in labels {
        close_canvas_window(app, &label);
    }
    notify_worker();
}

fn emit_visibility(app: &AppHandle, label: &str, occluded: bool, suspended: bool) {
    let _ = app.emit_to(
        label,
        VISIBILITY_EVENT,
        DesktopWidgetsVisibilityPayload {
            visible: !occluded && !suspended,
            occluded,
            suspended,
        },
    );
}

fn broadcast_monitors(app: &AppHandle, labels: &[String], monitors: &[DesktopMonitorInfo]) {
    for label in labels {
        let _ = app.emit_to(label, MONITORS_CHANGED_EVENT, monitors);
    }
    let _ = app.emit_to(SETTINGS_WINDOW_LABEL, MONITORS_CHANGED_EVENT, monitors);
    let _ = crate::island::entry::tell(app, MONITORS_CHANGED_EVENT, monitors);
}

fn reconcile_windows(app: &AppHandle, notify_if_changed: bool) -> Result<(), String> {
    let monitors = app.available_monitors().unwrap_or_default();
    let monitor_infos = list_monitors(app);
    let connected_keys: Vec<String> = monitors.iter().map(monitor_key_of).collect();
    let primary_key = app.primary_monitor().ok().flatten().map(|monitor| monitor_key_of(&monitor));

    let (enabled, requested, existing_slots, previous_monitors, mut next_slot_id) = {
        let guard = state_lock()
            .lock()
            .map_err(|_| "Desktop widgets state lock was poisoned.".to_string())?;
        (
            guard.enabled,
            guard.requested_monitor_keys.clone(),
            guard.slots.clone(),
            guard.last_monitors.clone(),
            guard.next_slot_id,
        )
    };
    if !enabled {
        return Ok(());
    }
    let target_keys = resolve_active_monitor_keys(&requested, &connected_keys, primary_key.as_deref());
    if target_keys.is_empty() {
        return Err("No display was found for desktop widgets.".to_string());
    }

    let mut kept_slots = Vec::new();
    let mut removed_labels = Vec::new();
    for slot in existing_slots {
        if target_keys.contains(&slot.monitor_key) && app.get_webview_window(&slot.label).is_some() {
            kept_slots.push(slot);
        } else {
            removed_labels.push(slot.label);
        }
    }
    for label in removed_labels {
        close_canvas_window(app, &label);
    }

    let mut next_slots = Vec::new();
    for key in target_keys {
        let Some(monitor) = monitors.iter().find(|mon| monitor_key_of(mon) == key) else {
            continue;
        };
        if let Some(pos) = kept_slots.iter().position(|slot| slot.monitor_key == key) {
            let mut slot = kept_slots.remove(pos);
            if let Some(window) = app.get_webview_window(&slot.label) {
                let next_work = screen::monitor_work_rect(monitor);
                if slot.work_rect != next_work {
                    slot.work_rect = position_window_to_monitor(&window, monitor)?;
                    emit_frame(app, &window, slot.work_rect, true);
                } else {
                    keep_canvas_bottom(&window);
                }
            }
            next_slots.push(slot);
        } else {
            let label = window_label_for_slot(next_slot_id);
            next_slot_id = next_slot_id.wrapping_add(1);
            let work = create_canvas_window(app, &label, monitor, &key)?;
            next_slots.push(CanvasSlot {
                label,
                monitor_key: key,
                work_rect: work,
                rects: Vec::new(),
                interactive: false,
                click_through: true,
                occluded: false,
                suspended: false,
                occluded_since_ms: None,
            });
        }
    }

    let monitors_changed = previous_monitors != monitor_infos;
    let labels: Vec<String> = next_slots.iter().map(|slot| slot.label.clone()).collect();
    if let Ok(mut guard) = state_lock().lock() {
        guard.next_slot_id = next_slot_id;
        guard.slots = next_slots;
        guard.last_monitors = monitor_infos.clone();
    }
    if notify_if_changed && monitors_changed {
        broadcast_monitors(app, &labels, &monitor_infos);
    }
    Ok(())
}

fn current_frame(window: &WebviewWindow, work: (i32, i32, i32, i32)) -> Option<CanvasFramePayload> {
    let position = screen::window_position(window).ok()?;
    let size = screen::window_size(window).ok()?;
    let scale = screen::window_scale(window).ok()?;
    Some(frame_payload(work, scale, (position.x, position.y, size.width, size.height)))
}

fn emit_frame(app: &AppHandle, window: &WebviewWindow, work: (i32, i32, i32, i32), moved: bool) {
    let whole = (work.0, work.1, work.2.max(1) as u32, work.3.max(1) as u32);
    let payload = if moved { screen::window_scale(window).ok().map(|scale| frame_payload(work, scale, whole)) } else { current_frame(window, work) };
    if let Some(payload) = payload {
        let _ = app.emit_to(window.label(), FRAME_EVENT, payload);
    }
}

fn slot_work(label: &str) -> Option<(i32, i32, i32, i32)> {
    state_lock()
        .lock()
        .ok()
        .and_then(|guard| guard.slots.iter().find(|slot| slot.label == label).map(|slot| slot.work_rect))
}

pub(crate) fn get_frame(window: &WebviewWindow) -> Option<CanvasFramePayload> {
    current_frame(window, slot_work(window.label())?)
}

pub(crate) fn cursor_target(app: &AppHandle) -> Option<DesktopCursorTarget> {
    let cursor = screen::cursor_position()?;
    let monitors = app.available_monitors().ok()?;
    let entries: Vec<MonitorSample> = monitors
        .iter()
        .map(|monitor| {
            let origin = screen::monitor_origin(monitor);
            let size = screen::monitor_size(monitor);
            MonitorSample { key: monitor_key_of(monitor), bounds: (origin.x, origin.y, size.width as i32, size.height as i32), work: screen::monitor_work_rect(monitor), scale: screen::monitor_scale(monitor) }
        })
        .collect();
    resolve_cursor_target(cursor, &entries)
}

pub(crate) fn set_frame(window: &WebviewWindow, frame: CanvasFrame) -> Result<Option<CanvasFramePayload>, String> {
    let Some(work) = slot_work(window.label()) else {
        return Ok(None);
    };
    let scale = screen::window_scale(window)?;
    let factor = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let clamped = clamp_frame(frame, f64::from(work.2) / factor, f64::from(work.3) / factor);
    let size = screen::window_size(window)?;
    let plan = plan_canvas_move(work, scale, clamped, (size.width, size.height));
    let (x, y, width, height) = plan.target;
    #[cfg(windows)]
    if screen::window_position(window)? == PhysicalPosition::new(x, y) && size == PhysicalSize::new(width, height)
        || set_win32_bounds(window, x, y, width, height)
    {
        return Ok(current_frame(window, work));
    }
    if plan.growing {
        screen::set_window_position(window, PhysicalPosition::new(x, y))?;
        screen::set_window_size(window, PhysicalSize::new(width, height))?;
    } else {
        screen::set_window_size(window, PhysicalSize::new(width, height))?;
        screen::set_window_position(window, PhysicalPosition::new(x, y))?;
    }
    Ok(Some(plan.payload))
}

fn slot_hit(window: &WebviewWindow, rects: &[WidgetRect], cursor: Option<(f64, f64)>) -> bool {
    let Some((cursor_x, cursor_y)) = cursor else {
        return false;
    };
    let (Ok(origin), Ok(scale)) = (screen::window_position(window), screen::window_scale(window)) else {
        return false;
    };
    point_in_widget_rects(
        f64::from(origin.x),
        f64::from(origin.y),
        scale,
        rects,
        cursor_x,
        cursor_y,
    )
}

fn start_worker(app: &AppHandle) {
    WORKER_STOP.store(false, Ordering::SeqCst);
    if WORKER_RUNNING.swap(true, Ordering::SeqCst) {
        notify_worker();
        return;
    }
    let handle = app.clone();
    let _ = thread::Builder::new().name("desktop-widgets-watch".into()).spawn(move || {
        let started = Instant::now();
        let mut last_occlusion_ms: u64 = 0;
        let own_pid = std::process::id();
        let mut rest = crate::cursor_rest::CursorRest::default();
        loop {
            if WORKER_STOP.load(Ordering::SeqCst) {
                break;
            }
            let (enabled, slots, last_monitors) = match state_lock().lock() {
                Ok(guard) => (guard.enabled, guard.slots.clone(), guard.last_monitors.clone()),
                Err(_) => break,
            };
            #[cfg(windows)]
            let (desktop_layer_enabled, plugin_desktop_count) = (
                super::is_desktop_layer_enabled(),
                crate::plugin_kernel::plugin_windows::visible_desktop_layer_count(),
            );
            #[cfg(not(windows))]
            let (desktop_layer_enabled, plugin_desktop_count) = (false, 0);
            if !should_keep_worker_running(enabled, slots.len(), desktop_layer_enabled, plugin_desktop_count) {
                break;
            }
            let has_canvas = enabled && !slots.is_empty();
            let now_ms = started.elapsed().as_millis() as u64;
            let mut any_active = false;
            let mut resting = true;

            if has_canvas {
                let cursor = screen::cursor_position();
                resting = rest.observe(cursor);
                for slot in &slots {
                    let Some(window) = handle.get_webview_window(&slot.label) else {
                        continue;
                    };
                    let hit = slot.interactive || slot_hit(&window, &slot.rects, cursor);
                    if hit || slot.interactive {
                        any_active = true;
                    }
                    let should_pass_through = !hit;
                    if !canvas_click_through_is(&window, should_pass_through, slot.click_through)
                        && set_canvas_click_through(&window, should_pass_through)
                    {
                        if let Ok(mut guard) = state_lock().lock() {
                            if let Some(target) = guard.slots.iter_mut().find(|item| item.label == slot.label) {
                                target.click_through = should_pass_through;
                            }
                        }
                    }
                    if hit && slot.suspended {
                        schedule_resume_canvas(&handle, &slot.label);
                        if let Ok(mut guard) = state_lock().lock() {
                            if let Some(target) = guard.slots.iter_mut().find(|item| item.label == slot.label) {
                                target.suspended = false;
                                target.occluded = false;
                                target.occluded_since_ms = None;
                            }
                        }
                        emit_visibility(&handle, &slot.label, false, false);
                    }
                }
            }

            if now_ms.saturating_sub(last_occlusion_ms) >= OCCLUSION_CHECK_MS {
                last_occlusion_ms = now_ms;
                #[cfg(windows)]
                let plugin_candidates = if desktop_layer_enabled {
                    crate::plugin_kernel::plugin_windows::desktop_layer_windows()
                } else {
                    Vec::new()
                };
                #[cfg(windows)]
                let desktop_owner =
                    needs_desktop_owner_lookup(has_canvas, desktop_layer_enabled, &plugin_candidates)
                        .then(crate::win32::desktop_layer::current_desktop_owner)
                        .flatten();
                if has_canvas {
                    let current_monitors = list_monitors(&handle);
                    let work_changed = handle.available_monitors().ok().is_some_and(|monitors| {
                        slots.iter().any(|slot| {
                            monitors
                                .iter()
                                .find(|mon| monitor_key_of(mon) == slot.monitor_key)
                                .is_none_or(|mon| screen::monitor_work_rect(mon) != slot.work_rect)
                        })
                    });
                    if current_monitors != last_monitors || work_changed {
                        let sync_handle = handle.clone();
                        let _ = handle.run_on_main_thread(move || {
                            let _ = reconcile_windows(&sync_handle, true);
                        });
                    }

                    #[cfg(windows)]
                    {
                        let slot_args: Vec<CanvasPatrolSlot> = slots
                            .iter()
                            .map(|s| CanvasPatrolSlot { label: s.label.clone(), work_rect: s.work_rect, occluded: s.occluded, suspended: s.suspended, occluded_since_ms: s.occluded_since_ms })
                            .collect();
                        for update in super::native::run_canvas_patrol(
                            &handle,
                            own_pid,
                            now_ms,
                            SUSPEND_AFTER_MS,
                            desktop_owner,
                            &slot_args,
                        ) {
                            if update.visibility_changed {
                                emit_visibility(&handle, &update.label, update.occluded, update.next_suspended);
                            }
                            if let Ok(mut guard) = state_lock().lock() {
                                if let Some(target) = guard.slots.iter_mut().find(|item| item.label == update.label) {
                                    target.occluded = update.occluded;
                                    target.suspended = update.next_suspended;
                                    target.occluded_since_ms = update.next_since;
                                }
                            }
                        }
                    }
                    #[cfg(not(windows))]
                    for slot in &slots {
                        let Some(window) = handle.get_webview_window(&slot.label) else {
                            continue;
                        };
                        let occluded = super::native::is_canvas_occluded(&window, own_pid, slot.work_rect);
                        let next_since = if occluded { slot.occluded_since_ms.or(Some(now_ms)) } else { None };
                        if occluded != slot.occluded {
                            emit_visibility(&handle, &slot.label, occluded, slot.suspended);
                        }
                        if let Ok(mut guard) = state_lock().lock() {
                            if let Some(target) = guard.slots.iter_mut().find(|item| item.label == slot.label) {
                                target.occluded = occluded;
                                target.occluded_since_ms = next_since;
                            }
                        }
                    }
                }
                #[cfg(windows)]
                super::native::run_plugin_patrol(&handle, desktop_layer_enabled, desktop_owner, &plugin_candidates);
            }

            let delay = if !has_canvas {
                OCCLUSION_CHECK_MS
            } else {
                match (any_active, resting) {
                    (true, _) => ACTIVE_POLL_MS,
                    (false, true) => RESTING_POLL_MS,
                    (false, false) => IDLE_POLL_MS,
                }
            };
            wait_worker(Duration::from_millis(delay));
        }
        WORKER_RUNNING.store(false, Ordering::SeqCst);
        let stop_requested = WORKER_STOP.load(Ordering::SeqCst);
        let canvas_state = (!stop_requested)
            .then(|| state_lock().lock().ok().map(|guard| (guard.enabled, guard.slots.len())))
            .flatten();
        #[cfg(windows)]
        let (desktop_layer_enabled, plugin_desktop_count) = if canvas_state.is_some() {
            (
                super::is_desktop_layer_enabled(),
                crate::plugin_kernel::plugin_windows::visible_desktop_layer_count(),
            )
        } else {
            (false, 0)
        };
        #[cfg(not(windows))]
        let (desktop_layer_enabled, plugin_desktop_count) = (false, 0);
        if should_restart_worker_on_exit(
            stop_requested,
            canvas_state,
            desktop_layer_enabled,
            plugin_desktop_count,
        ) {
            start_worker(&handle);
        }
    });
}

pub(crate) fn status(app: &AppHandle) -> DesktopWidgetsStatus {
    let (open, visible, suspended, monitor_key, monitor_keys) = state_lock()
        .lock()
        .map(|guard| {
            let live: Vec<&CanvasSlot> = guard
                .slots
                .iter()
                .filter(|slot| app.get_webview_window(&slot.label).is_some())
                .collect();
            let open = !live.is_empty();
            let visible = live.iter().any(|slot| !slot.occluded && !slot.suspended);
            let suspended = open && live.iter().all(|slot| slot.suspended);
            let monitor_keys: Vec<String> = live.iter().map(|slot| slot.monitor_key.clone()).collect();
            let monitor_key = guard
                .preferred_monitor_key
                .clone()
                .or_else(|| monitor_keys.first().cloned());
            (open, visible, suspended, monitor_key, monitor_keys)
        })
        .unwrap_or((false, false, false, None, Vec::new()));
    DesktopWidgetsStatus {
        supported: true,
        open,
        visible,
        suspended,
        monitor_key,
        monitor_keys,
        platform: platform_name().to_string(),
    }
}

pub(crate) fn set_enabled(
    app: AppHandle,
    enabled: bool,
    monitor_key: Option<String>,
    monitor_keys: Option<Vec<String>>,
) -> Result<DesktopWidgetsStatus, UserError> {
    let requested = normalize_requested_keys(monitor_key.clone(), monitor_keys);
    let handle = app.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let result = if !enabled {
            destroy_all_windows(&handle);
            crate::plugin_kernel::plugin_windows::close_for_widget_instance(None);
            Ok(())
        } else {
            if let Ok(mut guard) = state_lock().lock() {
                guard.enabled = true;
                guard.preferred_monitor_key = monitor_key;
                guard.requested_monitor_keys = requested;
            }
            reconcile_windows(&handle, false).map(|()| {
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

pub(crate) fn set_rects(label: &str, rects: Vec<WidgetRect>) {
    if let Ok(mut guard) = state_lock().lock() {
        if let Some(slot) = guard.slots.iter_mut().find(|item| item.label == label) {
            slot.rects = rects;
        }
    }
}

pub(crate) fn set_interactive(label: &str, interactive: bool) {
    if let Ok(mut guard) = state_lock().lock() {
        if let Some(slot) = guard.slots.iter_mut().find(|item| item.label == label) {
            slot.interactive = interactive;
        }
    }
}

pub(crate) fn disable(app: &AppHandle) {
    WORKER_STOP.store(true, Ordering::SeqCst);
    notify_worker();
    let labels: Vec<String> = state_lock()
        .lock()
        .map(|mut guard| {
            guard.enabled = false;
            guard.slots.drain(..).map(|slot| slot.label).collect()
        })
        .unwrap_or_default();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        for label in labels {
            close_canvas_window(&handle, &label);
        }
        crate::plugin_kernel::plugin_windows::close_for_widget_instance(None);
        crate::plugin_kernel::plugin_windows::sync_desktop_layer_enabled(&handle, false);
    });
}

pub(crate) fn ensure_desktop_layer_watch(app: &AppHandle) {
    #[cfg(windows)]
    {
        if super::is_desktop_layer_enabled()
            && crate::plugin_kernel::plugin_windows::visible_desktop_layer_count() > 0
        {
            start_worker(app);
            return;
        }
    }
    #[cfg(not(windows))]
    let _ = app;
    notify_worker();
}

pub(crate) fn notify_desktop_layer_watch() {
    notify_worker();
}

pub(crate) fn worker_running() -> bool {
    WORKER_RUNNING.load(Ordering::Acquire)
}

pub(crate) fn shutdown() {
    WORKER_STOP.store(true, Ordering::SeqCst);
    notify_worker();
}
