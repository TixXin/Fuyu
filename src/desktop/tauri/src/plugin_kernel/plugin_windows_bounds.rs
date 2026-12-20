#[cfg(windows)]
use std::{
    collections::{HashMap, HashSet},
    sync::{mpsc, Mutex, OnceLock, PoisonError},
};

use tauri::AppHandle;
#[cfg(windows)]
use tauri::WebviewWindow;

use fuyu_kernel::plugin_kernel::plugin_windows::{DisplaySpace, PhysicalMonitor};
#[cfg(windows)]
use fuyu_kernel::plugin_kernel::plugin_windows::{
    physical_size_for_scale, plan_window_bounds_update, resolve_resized_logical_size, PhysicalBounds,
};

use crate::island::screen;

use super::super::plugin_windows::hit_test::{self, DisplayWorkArea};

#[cfg(windows)]
#[derive(Default)]
struct BoundsGuardState {
    programmatic_depth: HashMap<String, usize>,
    dpi_resize_pending: HashSet<String>,
}

#[cfg(windows)]
static BOUNDS_GUARD: OnceLock<Mutex<BoundsGuardState>> = OnceLock::new();

#[cfg(windows)]
fn guard_state() -> std::sync::MutexGuard<'static, BoundsGuardState> {
    BOUNDS_GUARD
        .get_or_init(|| Mutex::new(BoundsGuardState::default()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

#[cfg(windows)]
struct ProgrammaticBoundsGuard {
    label: String,
}

#[cfg(windows)]
impl ProgrammaticBoundsGuard {
    fn enter(label: &str) -> Self {
        let mut state = guard_state();
        *state.programmatic_depth.entry(label.to_owned()).or_insert(0) += 1;
        Self { label: label.to_owned() }
    }
}

#[cfg(windows)]
impl Drop for ProgrammaticBoundsGuard {
    fn drop(&mut self) {
        let mut state = guard_state();
        if let Some(depth) = state.programmatic_depth.get_mut(&self.label) {
            if *depth <= 1 {
                state.programmatic_depth.remove(&self.label);
            } else {
                *depth -= 1;
            }
        }
    }
}

#[cfg(windows)]
fn is_programmatic(label: &str) -> bool {
    guard_state()
        .programmatic_depth
        .get(label)
        .is_some_and(|&depth| depth > 0)
}

#[cfg(windows)]
pub(super) fn note_dpi_change(label: &str) {
    let mut state = guard_state();
    if state.programmatic_depth.get(label).copied().unwrap_or(0) == 0 {
        state.dpi_resize_pending.insert(label.to_owned());
    }
}

#[cfg(windows)]
fn clear_dpi_resize_pending(label: &str) {
    guard_state().dpi_resize_pending.remove(label);
}

#[cfg(windows)]
fn take_dpi_resize_pending(label: &str) -> bool {
    guard_state().dpi_resize_pending.remove(label)
}

pub(super) fn forget_window(label: &str) {
    #[cfg(windows)]
    {
        let mut state = guard_state();
        state.programmatic_depth.remove(label);
        state.dpi_resize_pending.remove(label);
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
    let ignore = is_programmatic(label) || take_dpi_resize_pending(label);
    resolve_resized_logical_size(
        resizable,
        ignore,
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
    let _guard = ProgrammaticBoundsGuard::enter(window.label());
    let space = display_space(app);
    let logical_size = next_size.unwrap_or(stored_logical_size);
    let current_1 = read_physical_bounds(window)?;
    let scale_1 = actual_window_scale(window);
    let Some(target_1) =
        plan_window_bounds_update(&space, current_1, scale_1, next_pos, next_size, stored_logical_size)
    else {
        return Ok(());
    };
    set_physical_bounds(window, target_1)?;

    let after_1 = read_physical_bounds(window)?;
    let scale_2 = actual_window_scale(window);
    let Some(target_2) =
        plan_window_bounds_update(&space, after_1, scale_2, next_pos, next_size, stored_logical_size)
    else {
        clear_dpi_resize_pending(window.label());
        return Ok(());
    };
    if after_1 != target_2 {
        set_physical_bounds(window, target_2)?;
        if let Ok(after_2) = read_physical_bounds(window) {
            let scale_3 = actual_window_scale(window);
            if (scale_3 - scale_2).abs() > 1e-6 {
                let (exp_w, exp_h) = physical_size_for_scale(logical_size, scale_3);
                if after_2.width != exp_w || after_2.height != exp_h {
                    let _ = set_physical_bounds(
                        window,
                        PhysicalBounds { x: after_2.x, y: after_2.y, width: exp_w, height: exp_h },
                    );
                }
            }
        }
    }
    clear_dpi_resize_pending(window.label());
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
