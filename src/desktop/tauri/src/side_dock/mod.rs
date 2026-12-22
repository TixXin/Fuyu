pub(crate) mod geometry;
pub(crate) mod glass;
#[cfg(target_os = "macos")]
mod glass_macos;
mod screens;

use serde::Serialize;
use std::{
    collections::HashMap,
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

use crate::island::screen;
use geometry::{cursor_hits_dock, dock_window_rect, pick_outer_monitor, DockHitShape, ScreenRect, SideDockEdge};

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_window_label(label: &str) -> bool {
    label == geometry::LEFT_LABEL || label == geometry::RIGHT_LABEL
}

pub(crate) const OPEN_PAGE_EVENT: &str = "side-dock-open-page";
pub(crate) const HOVER_EVENT: &str = "side-dock-hover";
pub(crate) const PREVIEW_EVENT: &str = "side-dock-preview";

const IDLE_POLL_MS: u64 = 36;
const RESTING_POLL_MS: u64 = 120;
const HIDDEN_PARK_MS: u64 = 500;
const EMPTY_PARK_SECS: u64 = 30;
const ACTIVE_POLL_MS: u64 = 20;
const MONITOR_CHECK_INTERVAL_TICKS: u32 = 55;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenPagePayload {
    edge: SideDockEdge,
    page: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HoverPayload {
    edge: SideDockEdge,
    inside: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewPayload {
    edge: SideDockEdge,
    open: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct EdgeGeometry {
    width: f64,
    height: f64,
    along: f64,
}

#[derive(Clone, Copy, PartialEq)]
struct EdgeWindowRect {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    scale: f64,
}

#[derive(Clone, Copy)]
struct EdgeRuntime {
    shape: DockHitShape,
    geometry: EdgeGeometry,
    monitor_work: Option<ScreenRect>,
    window_rect: Option<EdgeWindowRect>,
    visible: bool,
    inside: bool,
    ignoring: bool,
}

static WATCHER_STARTED: AtomicBool = AtomicBool::new(false);
static WATCHER_THREAD: OnceLock<thread::Thread> = OnceLock::new();

fn wake_watcher() {
    if let Some(thread) = WATCHER_THREAD.get() {
        thread.unpark();
    }
}
static RUNTIME_STATE: OnceLock<Mutex<HashMap<SideDockEdge, EdgeRuntime>>> = OnceLock::new();

fn runtime_map() -> &'static Mutex<HashMap<SideDockEdge, EdgeRuntime>> {
    RUNTIME_STATE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn default_shape(edge: SideDockEdge) -> DockHitShape {
    DockHitShape {
        edge,
        expanded: false,
        strip_width: 0.0,
        strip_height: 0.0,
        gap: 0.0,
    }
}

fn upsert_edge_runtime(
    edge: SideDockEdge,
    shape: DockHitShape,
    geometry: EdgeGeometry,
    placement: Option<(ScreenRect, EdgeWindowRect)>,
) {
    if let Ok(mut map) = runtime_map().lock() {
        map.entry(edge)
            .and_modify(|entry| {
                entry.shape = shape;
                entry.geometry = geometry;
                if let Some((work, rect)) = placement {
                    entry.monitor_work = Some(work);
                    entry.window_rect = Some(rect);
                }
            })
            .or_insert(EdgeRuntime {
                shape,
                geometry,
                monitor_work: placement.map(|(work, _)| work),
                window_rect: placement.map(|(_, rect)| rect),
                visible: false,
                inside: false,
                ignoring: false,
            });
    }
    wake_watcher();
}

fn set_edge_visible(edge: SideDockEdge, visible: bool) {
    if let Ok(mut map) = runtime_map().lock() {
        if let Some(entry) = map.get_mut(&edge) {
            entry.visible = visible;
            if !visible {
                entry.inside = false;
            }
        }
    }
    wake_watcher();
}

fn set_edge_placement(edge: SideDockEdge, work: ScreenRect, rect: EdgeWindowRect) {
    if let Ok(mut map) = runtime_map().lock() {
        if let Some(entry) = map.get_mut(&edge) {
            entry.monitor_work = Some(work);
            entry.window_rect = Some(rect);
        }
    }
}

fn remove_edge_state(edge: SideDockEdge) {
    if let Ok(mut map) = runtime_map().lock() {
        map.remove(&edge);
    }
}

fn ensure_hover_watcher(app: &AppHandle) {
    if WATCHER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    let _ = thread::Builder::new().name("side-dock-hover".into()).spawn(move || {
        let _ = WATCHER_THREAD.set(thread::current());
        let mut tick: u32 = 0;
        let mut rest = crate::cursor_rest::CursorRest::default();
        loop {
            let entries: Vec<(SideDockEdge, EdgeRuntime)> = runtime_map()
                .lock()
                .map(|map| map.iter().map(|(&k, &v)| (k, v)).collect())
                .unwrap_or_default();
            if entries.is_empty() {
                thread::park_timeout(Duration::from_secs(EMPTY_PARK_SECS));
                continue;
            }
            tick = tick.wrapping_add(1);
            let system_changed = screens::take_due(Instant::now());
            let check_monitors = system_changed || tick.is_multiple_of(MONITOR_CHECK_INTERVAL_TICKS);
            let cursor = screen::cursor_position();
            let resting = rest.observe(cursor);
            let any_visible = entries.iter().any(|(_, state)| state.visible);
            let mut any_active = false;
            for (edge, state) in entries {
                let Some(window) = handle.get_webview_window(edge.label()) else {
                    continue;
                };
                if check_monitors {
                    if let Some(monitor) = target_monitor(&handle, edge) {
                        if screens::should_place(system_changed, state.monitor_work, monitor_work_rect(&monitor)) {
                            let h = handle.clone();
                            let geom = state.geometry;
                            let _ = handle.run_on_main_thread(move || {
                                if let Some(win) = h.get_webview_window(edge.label()) {
                                    if let Ok(Some((work, rect))) = apply_geometry(&h, &win, edge, geom.width, geom.height, geom.along) {
                                        set_edge_placement(edge, work, rect);
                                    }
                                }
                            });
                        }
                    }
                }
                if !state.visible {
                    continue;
                }
                let Some((cx, cy)) = cursor else {
                    continue;
                };
                let rect = match state.window_rect {
                    Some(rect) => rect,
                    None => {
                        let (Ok(pos), Ok(size), Ok(scale)) = (
                            screen::window_position(&window),
                            screen::window_size(&window),
                            screen::window_scale(&window),
                        ) else {
                            continue;
                        };
                        let resolved = EdgeWindowRect {
                            left: f64::from(pos.x),
                            top: f64::from(pos.y),
                            width: f64::from(size.width.max(1)),
                            height: f64::from(size.height.max(1)),
                            scale,
                        };
                        if let Ok(mut map) = runtime_map().lock() {
                            if let Some(entry) = map.get_mut(&edge) {
                                entry.window_rect = Some(resolved);
                            }
                        }
                        resolved
                    }
                };
                let inside = cursor_hits_dock(
                    rect.left,
                    rect.top,
                    rect.width,
                    rect.height,
                    rect.scale,
                    state.shape,
                    cx,
                    cy,
                );
                if inside || state.shape.expanded {
                    any_active = true;
                }
                let should_ignore = state.shape.expanded && !inside;
                if should_ignore != state.ignoring {
                    let _ = window.set_ignore_cursor_events(should_ignore);
                }
                if inside != state.inside {
                    let _ = handle.emit_to(edge.label(), HOVER_EVENT, HoverPayload { edge, inside });
                    #[cfg(target_os = "macos")]
                    crate::macos::island_panel::set_hover_key_look(&handle, edge.label(), inside);
                }
                if let Ok(mut map) = runtime_map().lock() {
                    if let Some(entry) = map.get_mut(&edge) {
                        entry.inside = inside;
                        entry.ignoring = should_ignore;
                    }
                }
            }
            let wait = match (any_active, any_visible, resting) {
                (true, _, _) => ACTIVE_POLL_MS,
                (false, false, _) => HIDDEN_PARK_MS,
                (false, true, true) => RESTING_POLL_MS,
                (false, true, false) => IDLE_POLL_MS,
            };
            thread::park_timeout(screens::limit_wait(Duration::from_millis(wait), Instant::now()));
        }
    });
}

fn monitor_full_rect(monitor: &Monitor) -> ScreenRect {
    let origin = screen::monitor_origin(monitor);
    let size = screen::monitor_size(monitor);
    ScreenRect {
        left: origin.x,
        top: origin.y,
        width: size.width as i32,
        height: size.height as i32,
    }
}

fn monitor_work_rect(monitor: &Monitor) -> ScreenRect {
    let (left, top, width, height) = screen::monitor_work_rect(monitor);
    ScreenRect { left, top, width, height }
}

fn target_monitor(app: &AppHandle, edge: SideDockEdge) -> Option<Monitor> {
    let monitors = app.available_monitors().ok()?;
    if monitors.is_empty() {
        return app.primary_monitor().ok().flatten();
    }
    let primary_rect = app.primary_monitor().ok().flatten().map(|m| monitor_full_rect(&m));
    let rects: Vec<ScreenRect> = monitors.iter().map(monitor_full_rect).collect();
    let primary_index = primary_rect.and_then(|target| rects.iter().position(|rect| *rect == target));
    let chosen = pick_outer_monitor(edge, primary_index, &rects)?;
    monitors.into_iter().nth(chosen)
}

fn apply_geometry(
    app: &AppHandle,
    window: &WebviewWindow,
    edge: SideDockEdge,
    width: f64,
    height: f64,
    along: f64,
) -> Result<Option<(ScreenRect, EdgeWindowRect)>, String> {
    let Some(monitor) = target_monitor(app, edge) else {
        return Ok(None);
    };
    let work = monitor_work_rect(&monitor);
    let scale = screen::monitor_scale(&monitor);
    let (x, y, w, h) = dock_window_rect(edge, work, scale, width, height, along);
    let current_w = screen::window_size(window).map(|s| s.width).unwrap_or(0);
    if edge == SideDockEdge::Right && w > current_w {
        screen::set_window_position(window, PhysicalPosition::new(x, y))?;
        screen::set_window_size(window, PhysicalSize::new(w, h))?;
    } else {
        screen::set_window_size(window, PhysicalSize::new(w, h))?;
        screen::set_window_position(window, PhysicalPosition::new(x, y))?;
    }
    let rect = EdgeWindowRect {
        left: f64::from(x),
        top: f64::from(y),
        width: f64::from(w.max(1)),
        height: f64::from(h.max(1)),
        scale,
    };
    Ok(Some((work, rect)))
}

fn create_window(app: &AppHandle, edge: SideDockEdge, width: f64, height: f64) -> Result<WebviewWindow, String> {
    let label = edge.label();
    if let Some(existing) = app.get_webview_window(label) {
        return Ok(existing);
    }
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App(edge.url().into()))
        .title("Fuyu Side Dock")
        .inner_size(width.max(12.0), height.max(48.0))
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false);
    let window = builder
        .build()
        .map_err(|error| format!("Could not create {label}: {error}"))?;
    let handle = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if let Some(win) = handle.get_webview_window(label) {
                let _ = win.hide();
                set_edge_visible(edge, false);
                crate::webview_memory::hidden_auxiliary(&win);
            }
        }
        WindowEvent::ScaleFactorChanged { .. } => {
            if let Some(geom) = runtime_map().lock().ok().and_then(|map| map.get(&edge).map(|e| e.geometry)) {
                if let Some(win) = handle.get_webview_window(label) {
                    if let Ok(Some((work, rect))) = apply_geometry(&handle, &win, edge, geom.width, geom.height, geom.along) {
                        set_edge_placement(edge, work, rect);
                    }
                }
            }
        }
        _ => {}
    });
    #[cfg(windows)]
    if let Err(error) = screens::listen(&window) {
        eprintln!("Failed to listen for display changes in {label}: {error}");
    }
    #[cfg(target_os = "macos")]
    crate::macos::island_panel::make_side_dock_panel(&window)?;
    Ok(window)
}

fn show_window(app: &AppHandle, window: &WebviewWindow) -> Result<(), String> {
    crate::webview_memory::showing(window);
    #[cfg(target_os = "macos")]
    {
        if crate::macos::island_panel::show_panel_without_key(app, window.label()) {
            return Ok(());
        }
    }
    let _ = app;
    window.show().map_err(|error| error.to_string())
}

fn focus_window(app: &AppHandle, window: &WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        if crate::macos::island_panel::make_panel_key(app, window.label()) {
            return Ok(());
        }
    }
    let _ = app;
    window.set_focus().map_err(|error| error.to_string())
}

fn destroy_window(app: &AppHandle, edge: SideDockEdge) {
    remove_edge_state(edge);
    let label = edge.label();
    crate::webview_memory::forget(label);
    #[cfg(target_os = "macos")]
    crate::macos::island_panel::forget_panel(app, label);
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.hide();
        let _ = window.destroy();
    }
}

pub(crate) fn sync(
    app: &AppHandle,
    edge: SideDockEdge,
    enabled: bool,
    width: f64,
    height: f64,
    along: f64,
) -> Result<(), String> {
    let handle = app.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let result = if !enabled {
            destroy_window(&handle, edge);
            Ok(())
        } else {
            let geom = EdgeGeometry { width, height, along };
            upsert_edge_runtime(edge, default_shape(edge), geom, None);
            ensure_hover_watcher(&handle);
            create_window(&handle, edge, width, height).and_then(|window| {
                let placement = apply_geometry(&handle, &window, edge, width, height, along)?;
                upsert_edge_runtime(edge, default_shape(edge), geom, placement);
                show_window(&handle, &window)?;
                set_edge_visible(edge, true);
                Ok(())
            })
        };
        let _ = tx.send(result);
    })
    .map_err(|error| error.to_string())?;
    rx.recv().map_err(|error| error.to_string())?
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn set_side_dock_geometry(
    app: AppHandle,
    edge: SideDockEdge,
    width: f64,
    height: f64,
    along: f64,
    expanded: Option<bool>,
    strip_width: Option<f64>,
    strip_height: Option<f64>,
    gap: Option<f64>,
) -> Result<(), String> {
    let shape = DockHitShape {
        edge,
        expanded: expanded.unwrap_or(false),
        strip_width: strip_width.unwrap_or(0.0),
        strip_height: strip_height.unwrap_or(0.0),
        gap: gap.unwrap_or(0.0),
    };
    let geom = EdgeGeometry { width, height, along };
    upsert_edge_runtime(edge, shape, geom, None);
    ensure_hover_watcher(&app);
    let handle = app.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let result = if let Some(window) = handle.get_webview_window(edge.label()) {
            let _ = window.set_ignore_cursor_events(false);
            apply_geometry(&handle, &window, edge, width, height, along).map(|placement| {
                upsert_edge_runtime(edge, shape, geom, placement);
            })
        } else {
            Ok(())
        };
        let _ = tx.send(result);
    })
    .map_err(|error| error.to_string())?;
    rx.recv().map_err(|error| error.to_string())?
}

fn hide_window(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        if crate::macos::tray_panel::hide_tray_panel(window) {
            return Ok(());
        }
    }
    window.hide().map_err(|error| error.to_string())?;
    crate::webview_memory::hidden_auxiliary(window);
    Ok(())
}

pub(crate) fn set_visible(app: &AppHandle, edge: SideDockEdge, visible: bool) -> Result<(), String> {
    let handle = app.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let result = if let Some(window) = handle.get_webview_window(edge.label()) {
            if visible {
                show_window(&handle, &window).inspect(|()| set_edge_visible(edge, true))
            } else {
                hide_window(&window).inspect(|()| set_edge_visible(edge, false))
            }
        } else {
            Ok(())
        };
        let _ = tx.send(result);
    })
    .map_err(|error| error.to_string())?;
    rx.recv().map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn focus_side_dock(app: AppHandle, edge: SideDockEdge) -> Result<(), String> {
    let handle = app.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let result = if let Some(window) = handle.get_webview_window(edge.label()) {
            focus_window(&handle, &window)
        } else {
            Ok(())
        };
        let _ = tx.send(result);
    })
    .map_err(|error| error.to_string())?;
    rx.recv().map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn request_side_dock_page(app: AppHandle, edge: SideDockEdge, page: String) -> Result<(), String> {
    let label = edge.label();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(label) {
            if show_window(&handle, &window).is_ok() {
                set_edge_visible(edge, true);
            }
        }
    });
    let payload = OpenPagePayload { edge, page };
    let _ = app.emit_to(label, OPEN_PAGE_EVENT, payload);
    Ok(())
}

#[tauri::command]
pub async fn preview_side_dock(app: AppHandle, edge: SideDockEdge, open: bool) -> Result<(), String> {
    let label = edge.label();
    if open {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = handle.get_webview_window(label) {
                if show_window(&handle, &window).is_ok() {
                    set_edge_visible(edge, true);
                }
            }
        });
    }
    let payload = PreviewPayload { edge, open };
    let _ = app.emit_to(label, PREVIEW_EVENT, payload);
    Ok(())
}

macro_rules! tauri_commands {
    ($cb:ident [$($acc:tt)*] $($rest:ident);*) => {
        $cb!([$($acc)*
            crate::side_dock::set_side_dock_geometry,
            crate::side_dock::focus_side_dock,
            crate::side_dock::request_side_dock_page,
            crate::side_dock::preview_side_dock,
            crate::side_dock::glass::sync_side_dock_glass,
            crate::side_dock::glass::start_side_dock_glass_capture,
            crate::side_dock::glass::set_side_dock_glass_capture_options,
            crate::side_dock::glass::stop_side_dock_glass_capture,
        ] $($rest);*)
    };
}
pub(crate) use tauri_commands;
