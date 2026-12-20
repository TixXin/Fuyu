#[cfg(windows)]
use std::{
    collections::HashMap,
    sync::{mpsc, Mutex, OnceLock, PoisonError},
};

use tauri::AppHandle;
#[cfg(windows)]
use tauri::WebviewWindow;

use fuyu_kernel::plugin_kernel::plugin_windows::{DisplaySpace, PhysicalMonitor};
#[cfg(windows)]
use fuyu_kernel::plugin_kernel::plugin_windows::{
    classify_window_resize, physical_size_for_scale, plan_window_bounds_update,
    plan_window_move_preserving_size, ExpectedPhysicalSizes, PhysicalBounds,
};

use crate::island::screen;

use super::super::plugin_windows::hit_test::{self, DisplayWorkArea};

#[cfg(windows)]
static EXPECTED_SIZES: OnceLock<Mutex<HashMap<String, ExpectedPhysicalSizes>>> = OnceLock::new();

#[cfg(windows)]
fn expected_sizes_map() -> std::sync::MutexGuard<'static, HashMap<String, ExpectedPhysicalSizes>> {
    EXPECTED_SIZES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

#[cfg(windows)]
fn record_expected_size(label: &str, width: u32, height: u32) {
    expected_sizes_map()
        .entry(label.to_owned())
        .or_default()
        .record(width, height);
}

#[cfg(windows)]
pub(super) fn note_dpi_change(label: &str, phys_width: u32, phys_height: u32) {
    record_expected_size(label, phys_width, phys_height);
}

pub(super) fn forget_window(label: &str) {
    #[cfg(windows)]
    {
        expected_sizes_map().remove(label);
    }
    #[cfg(not(windows))]
    let _ = label;
}

#[cfg(windows)]
pub(super) fn resolve_window_resize(
    label: &str,
    resizable: bool,
    stored_logical_size: (f64, f64),
    phys_width: u32,
    phys_height: u32,
    window_scale: f64,
) -> Option<(f64, f64)> {
    let mut map = expected_sizes_map();
    let expected = map.entry(label.to_owned()).or_default();
    classify_window_resize(
        expected,
        resizable,
        stored_logical_size,
        phys_width,
        phys_height,
        window_scale,
    )
}

pub(super) fn physical_monitors(app: &AppHandle) -> Vec<PhysicalMonitor> {
    let monitors = app.available_monitors().unwrap_or_default();
    let primary = app.primary_monitor().ok().flatten().map(|m| (*m.position(), *m.size()));
    monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| {
            let raw_pos = *monitor.position();
            let raw_size = *monitor.size();
            let origin = screen::monitor_origin(monitor);
            let size = screen::monitor_size(monitor);
            let work = screen::monitor_work_rect(monitor);
            PhysicalMonitor {
                id: format!("{index}:{}x{}@{},{}", raw_size.width, raw_size.height, raw_pos.x, raw_pos.y),
                monitor_key: format!("{},{}:{}x{}", origin.x, origin.y, size.width, size.height),
                name: monitor.name().cloned(),
                primary: primary == Some((raw_pos, raw_size)),
                bounds: (origin.x, origin.y, size.width as i32, size.height as i32),
                work,
                scale: screen::monitor_scale(monitor).max(1.0),
            }
        })
        .collect()
}

pub(super) fn display_space(app: &AppHandle) -> DisplaySpace {
    DisplaySpace::from_monitors(&physical_monitors(app))
}

pub(super) fn display_work_areas(app: &AppHandle) -> Vec<DisplayWorkArea> {
    display_space(app).work_areas()
}

pub(super) fn logical_cursor(app: &AppHandle) -> Option<(f64, f64)> {
    let (cx, cy) = screen::cursor_position()?;
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        Some((cx, cy))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Some(display_space(app).physical_to_logical(cx, cy))
    }
}

pub(super) fn resolve_position(
    app: &AppHandle,
    explicit: Option<(f64, f64)>,
    anchor: Option<&str>,
    display_id: Option<&str>,
    size: (f64, f64),
) -> Option<(f64, f64)> {
    if anchor.is_none() && display_id.is_none() {
        return explicit;
    }
    let displays = display_work_areas(app);
    let cursor = if anchor == Some("cursor") { logical_cursor(app) } else { None };
    hit_test::resolve_window_position(explicit, anchor, display_id, size, cursor, &displays)
}

#[cfg(windows)]
fn actual_window_scale(window: &WebviewWindow) -> f64 {
    screen::window_scale(window)
        .ok()
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .unwrap_or(1.0)
}

#[cfg(windows)]
fn read_physical_bounds(window: &WebviewWindow) -> Result<PhysicalBounds, String> {
    let pos = screen::window_position(window)?;
    let size = screen::window_size(window)?;
    Ok(PhysicalBounds { x: pos.x, y: pos.y, width: size.width, height: size.height })
}

#[cfg(windows)]
fn set_physical_bounds(window: &WebviewWindow, b: PhysicalBounds) -> Result<(), String> {
    let applied = window
        .hwnd()
        .is_ok_and(|hwnd| crate::win32::window::set_bounds(hwnd, b.x, b.y, b.width, b.height));
    if !applied {
        screen::set_window_position(window, tauri::PhysicalPosition::new(b.x, b.y))?;
        screen::set_window_size(window, tauri::PhysicalSize::new(b.width, b.height))?;
    }
    Ok(())
}

#[cfg(windows)]
fn apply_window_bounds_on_main(
    app: &AppHandle,
    window: &WebviewWindow,
    next_pos: Option<(f64, f64)>,
    next_size: Option<(f64, f64)>,
    stored_logical_size: (f64, f64),
) -> Result<(), String> {
    let space = display_space(app);
    let label = window.label();
    let logical_size = next_size.unwrap_or(stored_logical_size);

    if let Some(pos) = next_pos {
        let current_1 = read_physical_bounds(window)?;
        let move_target = plan_window_move_preserving_size(&space, current_1, pos);
        if current_1 != move_target {
            set_physical_bounds(window, move_target)?;
            let after_move = read_physical_bounds(window)?;
            if (after_move.width, after_move.height) != (current_1.width, current_1.height) {
                record_expected_size(label, after_move.width, after_move.height);
            }
        }
    }

    let current_2 = read_physical_bounds(window)?;
    let scale_2 = actual_window_scale(window);
    let Some(target_2) =
        plan_window_bounds_update(&space, current_2, scale_2, next_pos, next_size, stored_logical_size)
    else {
        return Ok(());
    };
    if current_2 != target_2 {
        record_expected_size(label, target_2.width, target_2.height);
        set_physical_bounds(window, target_2)?;
        if let Ok(after_2) = read_physical_bounds(window) {
            if (after_2.width, after_2.height) != (target_2.width, target_2.height) {
                record_expected_size(label, after_2.width, after_2.height);
            }
            let scale_3 = actual_window_scale(window);
            if (scale_3 - scale_2).abs() > 1e-6 {
                let (exp_w, exp_h) = physical_size_for_scale(logical_size, scale_3);
                if after_2.width != exp_w || after_2.height != exp_h {
                    record_expected_size(label, exp_w, exp_h);
                    let _ = set_physical_bounds(
                        window,
                        PhysicalBounds { x: after_2.x, y: after_2.y, width: exp_w, height: exp_h },
                    );
                }
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn apply_window_bounds(
    app: &AppHandle,
    window: &WebviewWindow,
    next_pos: Option<(f64, f64)>,
    next_size: Option<(f64, f64)>,
    stored_logical_size: (f64, f64),
) -> Result<(), String> {
    let app_handle = app.clone();
    let target = window.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            let result = apply_window_bounds_on_main(
                &app_handle,
                &target,
                next_pos,
                next_size,
                stored_logical_size,
            );
            let _ = tx.send(result);
        })
        .map_err(|error| error.to_string())?;
    rx.recv().map_err(|error| error.to_string())?
}
